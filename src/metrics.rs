//! What the server uses of its machine. One thread looks once a second and
//! remembers five minutes, in memory of a fixed size. It allocates nothing
//! and never asks the database.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::clicks_worker::ClickQueue;
use crate::data::DataFolder;
use crate::data::clicks::Clicks;
use crate::data::machine::{Machine, Reading};
use crate::data::store::Db;
use crate::domain::{Metrics, Sample};
use crate::usecase::ports::{Disk, Meter};

/// How often to look.
const INTERVAL: Duration = Duration::from_secs(1);
/// How many samples are remembered: five minutes.
const KEPT: usize = 300;
/// Counters for the cores to share. More cores than this share some.
const TALLIES: usize = 64;

/// A counter on a cache line of its own, so that cores counting at once
/// do not slow each other down.
#[repr(align(128))]
#[derive(Default)]
struct Count(AtomicU64);

/// Counts one core's visits.
#[derive(Clone)]
pub struct Tally {
    counts: Arc<[Count; TALLIES]>,
    mine: usize,
}

impl Tally {
    /// Count one.
    pub fn add(&self) {
        if let Some(c) = self.counts.get(self.mine) {
            c.0.fetch_add(1, Ordering::Relaxed);
        }
    }
}

struct Ring {
    samples: [Sample; KEPT],
    /// Samples ever taken. The next one goes to this place, modulo
    /// [`KEPT`].
    taken: usize,
    memory_total: Option<i64>,
}

/// Turns each look at the machine, and the one before it, into a sample.
pub struct Ticker {
    machine: Machine,
    cores: f64,
    last: Reading,
    last_visits: u64,
    last_at: Instant,
    /// The time of the last sample, in milliseconds.
    stamp: i64,
}

/// Takes samples, and remembers the last ones.
pub struct Sampler {
    ring: Mutex<Ring>,
    /// The cores this process may use.
    cores: usize,
    counts: Arc<[Count; TALLIES]>,
    cores_counting: AtomicUsize,
    stopped: AtomicBool,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn percent(part: f64, whole: f64) -> f64 {
    if whole > 0.0 {
        (part / whole * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

impl Default for Sampler {
    fn default() -> Sampler {
        Sampler {
            ring: Mutex::new(Ring {
                samples: [Sample::default(); KEPT],
                taken: 0,
                memory_total: None,
            }),
            // Asked once, before the threads that serve requests are each
            // bound to one core: there the answer would be 1.
            cores: std::thread::available_parallelism().map_or(1, usize::from),
            counts: Arc::new(std::array::from_fn(|_| Count::default())),
            cores_counting: AtomicUsize::new(0),
            stopped: AtomicBool::new(false),
            thread: Mutex::new(None),
        }
    }
}

impl Sampler {
    /// Start the thread.
    ///
    /// # Errors
    /// When it cannot start.
    pub fn start() -> std::io::Result<Arc<Sampler>> {
        let sampler = Arc::new(Sampler::default());
        let s = sampler.clone();
        let thread = std::thread::Builder::new()
            .name("metrics".to_owned())
            .spawn(move || s.run())?;
        *lock(&sampler.thread) = Some(thread);
        Ok(sampler)
    }

    fn run(&self) {
        let mut ticker = self.ticker();
        let mut due = Instant::now() + INTERVAL;
        while !self.stopped.load(Ordering::Acquire) {
            let now = Instant::now();
            if now < due {
                std::thread::park_timeout(due - now);
                continue;
            }
            self.tick(&mut ticker);
            // A machine that slept has nothing to catch up on.
            due = (due + INTERVAL).max(now + INTERVAL / 2);
        }
    }

    /// Stop the thread.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(t) = lock(&self.thread).take() {
            t.thread().unpark();
            let _ = t.join();
        }
    }

    /// A counter for one more core.
    #[must_use]
    pub fn tally(&self) -> Tally {
        Tally {
            counts: self.counts.clone(),
            mine: self.cores_counting.fetch_add(1, Ordering::Relaxed) % TALLIES,
        }
    }

    fn visits(&self) -> u64 {
        let counts = self.counts.iter();
        counts.map(|c| c.0.load(Ordering::Relaxed)).sum()
    }

    /// Look for the first time.
    #[must_use]
    pub fn ticker(&self) -> Ticker {
        let machine = Machine::open();
        Ticker {
            cores: self.cores as f64,
            last: machine.read(),
            last_visits: self.visits(),
            last_at: Instant::now(),
            stamp: 0,
            machine,
        }
    }

    /// Take a sample.
    pub fn tick(&self, t: &mut Ticker) {
        let (at, now, visits) = (Instant::now(), t.machine.read(), self.visits());
        let seconds = (at - t.last_at).as_secs_f64();
        let wall = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        // Always later than the one before, even when the clock was set
        // back, since readers ask for what came after one.
        t.stamp = wall.max(t.stamp + 1);
        let used = now.used.saturating_sub(t.last.used).as_secs_f64();
        let sample = Sample {
            at: t.stamp,
            visits: if seconds > 0.0 {
                (visits - t.last_visits) as f64 / seconds
            } else {
                0.0
            },
            cpu: Some(percent(used, seconds * t.cores)),
            machine_cpu: now.ticks.zip(t.last.ticks).map(|(new, old)| {
                let since = |new: u64, old: u64| new.saturating_sub(old) as f64;
                percent(since(new.0, old.0), since(new.1, old.1))
            }),
            memory: now.memory,
            machine_memory: now.machine_memory.map(|(used, _)| used),
        };
        (t.last, t.last_visits, t.last_at) = (now, visits, at);

        let mut ring = lock(&self.ring);
        let place = ring.taken % KEPT;
        if let Some(s) = ring.samples.get_mut(place) {
            *s = sample;
        }
        ring.taken += 1;
        ring.memory_total = now.machine_memory.map(|(_, total)| total);
    }

    /// The samples taken after `after`, oldest first, and the memory the
    /// machine has.
    #[must_use]
    pub fn since(&self, after: i64) -> (Vec<Sample>, Option<i64>) {
        let ring = lock(&self.ring);
        let (new, old) = ring.samples.split_at(ring.taken % KEPT);
        let old = if ring.taken < KEPT { &[] } else { old };
        let skip = |part: &[Sample]| part.partition_point(|s| s.at <= after);
        let (old, new) = (&old[skip(old)..], &new[skip(new)..]);
        ([old, new].concat(), ring.memory_total)
    }
}

/// The samples, with what is only looked up when someone asks.
pub struct Gauges {
    /// Takes the samples.
    pub sampler: Arc<Sampler>,
    /// Links and accounts.
    pub db: Arc<Db>,
    /// Click history.
    pub clicks: Arc<Clicks>,
    /// Where clicks go.
    pub queue: Arc<ClickQueue>,
    /// The disk with all of it.
    pub disk: Arc<DataFolder>,
    /// When the server started.
    pub started_at: i64,
}

impl Meter for Gauges {
    fn read(&self, after: i64) -> Metrics {
        let (samples, memory_total) = self.sampler.since(after);
        let space = self.disk.space();
        Metrics {
            samples,
            interval_ms: i32::try_from(INTERVAL.as_millis()).unwrap_or(i32::MAX),
            started_at: self.started_at,
            cores: i32::try_from(self.sampler.cores).unwrap_or(i32::MAX),
            memory_total,
            disk_free: space.map(|s| s.free),
            disk_total: space.map(|s| s.total),
            database_bytes: self.db.bytes(),
            history_bytes: self.clicks.bytes(),
            clicks_dropped: i64::try_from(self.queue.dropped()).unwrap_or(i64::MAX),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_last_samples_in_order() {
        let s = Sampler::default();
        let mut t = s.ticker();
        assert!(s.since(0).0.is_empty());
        let tally = s.tally();
        tally.add();
        s.tick(&mut t);
        s.tick(&mut t);
        let (first, _) = s.since(0);
        assert_eq!(first.len(), 2);
        assert!(first[0].visits > 0.0 && first[1].visits == 0.0);
        for _ in 0..KEPT + 7 {
            s.tick(&mut t);
        }
        let (all, _) = s.since(0);
        assert_eq!(all.len(), KEPT);
        assert!(all.is_sorted_by(|a, b| a.at < b.at));
        assert_eq!(s.since(all[KEPT - 3].at).0, all[KEPT - 2..]);
        assert_eq!(s.since(all[4].at).0, all[5..]);
        assert!(s.since(all[KEPT - 1].at).0.is_empty());
    }
}
