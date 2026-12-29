//! What the kernel knows about this process and its machine. Reading it
//! allocates nothing: the files of `/proc` stay open and are read into the
//! stack.

use std::fs::File;
use std::os::unix::fs::FileExt;
use std::time::Duration;

use rustix::time::{ClockId, clock_gettime};

/// The first line of `/proc/stat` and of `/proc/self/statm`, and the first
/// three of `/proc/meminfo`, all fit.
const BUFFER: usize = 256;

/// One look at the machine. What it does not tell is missing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// The processor time this process has used.
    pub used: Duration,
    /// The ticks all cores were busy, and all their ticks.
    pub ticks: Option<(u64, u64)>,
    /// Bytes of memory this process has.
    pub memory: Option<i64>,
    /// Bytes of memory in use on the machine, and all it has.
    pub machine_memory: Option<(i64, i64)>,
}

/// The files to read. Only Linux has them.
pub struct Machine {
    stat: Option<File>,
    statm: Option<File>,
    meminfo: Option<File>,
    page: u64,
}

impl Machine {
    /// Open the files there are.
    #[must_use]
    pub fn open() -> Machine {
        let open = |path| File::open(path).ok();
        Machine {
            stat: open("/proc/stat"),
            statm: open("/proc/self/statm"),
            meminfo: open("/proc/meminfo"),
            page: rustix::param::page_size() as u64,
        }
    }

    /// Look now.
    #[must_use]
    pub fn read(&self) -> Reading {
        let used = clock_gettime(ClockId::ProcessCPUTime);
        let pages = read(self.statm.as_ref(), |s| numbers(s).nth(1));
        Reading {
            used: Duration::try_from(used).unwrap_or_default(),
            ticks: read(self.stat.as_ref(), ticks),
            memory: pages.and_then(|n| bytes(n.checked_mul(self.page)?)),
            machine_memory: read(self.meminfo.as_ref(), memory),
        }
    }
}

fn read<T>(file: Option<&File>, parse: impl FnOnce(&[u8]) -> Option<T>) -> Option<T> {
    let mut buffer = [0; BUFFER];
    let n = file?.read_at(&mut buffer, 0).ok()?;
    parse(buffer.get(..n)?)
}

fn bytes(n: u64) -> Option<i64> {
    i64::try_from(n).ok()
}

/// The numbers in `text`, whatever is between them.
fn numbers(text: &[u8]) -> impl Iterator<Item = u64> {
    text.split(|b| !b.is_ascii_digit())
        .filter(|n| !n.is_empty())
        .filter_map(|n| std::str::from_utf8(n).ok()?.parse().ok())
}

/// From `cpu  user nice system idle iowait irq softirq steal guest …`.
/// Guests are counted in user already.
fn ticks(stat: &[u8]) -> Option<(u64, u64)> {
    let line = stat.split(|b| *b == b'\n').next()?;
    let (mut idle, mut all, mut fields) = (0, 0, 0);
    for (i, n) in numbers(line).take(8).enumerate() {
        all += n;
        if i == 3 || i == 4 {
            idle += n;
        }
        fields += 1;
    }
    (fields >= 4).then_some((all - idle, all))
}

/// From `MemTotal: … kB`, `MemFree: …` and `MemAvailable: …`.
fn memory(meminfo: &[u8]) -> Option<(i64, i64)> {
    let of = |name: &[u8]| {
        let mut lines = meminfo.split(|b| *b == b'\n');
        let line = lines.find_map(|l| l.strip_prefix(name))?;
        numbers(line).next()?.checked_mul(1024)
    };
    let (total, free) = (of(b"MemTotal:")?, of(b"MemAvailable:")?);
    Some((bytes(total.saturating_sub(free))?, bytes(total)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_kernel_writes() {
        let stat = b"cpu  10 1 5 100 4 0 2 1 7 0\ncpu0 10 1 5 100 4 0 2 1 7 0\n";
        assert_eq!(ticks(stat), Some((19, 123)));
        assert_eq!(ticks(b"cpu"), None);
        let info = b"MemTotal:       16000 kB\nMemFree:  1000 kB\nMemAvailable:   12000 kB\nBuff";
        assert_eq!(memory(info), Some((4_096_000, 16_384_000)));
        assert_eq!(memory(b"MemTotal:       16000 kB\n"), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn knows_this_machine() {
        let r = Machine::open().read();
        let (used, total) = r.machine_memory.unwrap();
        assert!(r.memory.unwrap() > 1 << 20 && used > r.memory.unwrap() && total > used);
        let (busy, all) = r.ticks.unwrap();
        assert!(0 < busy && busy < all);
    }
}
