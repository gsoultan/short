//! Click history in TalusDB. It is only ever added to and deleted by age,
//! so each length of history has a database of its own, and TalusDB
//! drops old files by itself.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Duration;

use kakarot::{Error, Result};
use talus::{
    Aggregate, Filter, Key, Options, Query, RealEnv, Talus, Value, WriteBatch, field, source_in,
};

use crate::domain::{Day, RETENTION_DAYS, Share, Stats, TargetClicks};
use crate::usecase::ports::{ClickStats, LinkRow};

const DAY_SECS: i64 = 24 * 60 * 60;
const NANOS: u64 = 1_000_000_000;
const DAY: u64 = DAY_SECS as u64 * NANOS;
/// Rows shown in each list of statistics.
const TOP: usize = 10;

/// One visit to a link. It holds no address, only a keyed hash that tells
/// one visitor of one link from another.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Click {
    /// When, in nanoseconds since the Unix epoch.
    pub at: u64,
    /// The link.
    pub link: i64,
    /// Its owner; 0 for none.
    pub owner: i64,
    /// How long the owner keeps history, in days.
    pub retention_days: i32,
    /// The target it led to; 0 for the main address.
    pub target: i64,
    /// The country code; empty when not known.
    pub country: String,
    /// `phone`, `tablet`, `computer` or empty.
    pub device: &'static str,
    /// The browser; empty when not known.
    pub browser: String,
    /// The site it came from; empty when not known.
    pub referrer: String,
    /// The visitor's hash.
    pub visitor: i64,
}

/// The click databases, one for each of [`RETENTION_DAYS`].
pub struct Clicks {
    dbs: Vec<(i32, Talus)>,
}

fn talus(e: talus::Error) -> Error {
    Error::internal(e)
}

impl Clicks {
    /// Open the databases under `dir`, creating them when missing.
    ///
    /// # Errors
    /// When the folder cannot be used, or another process has it open.
    pub fn open(dir: &Path) -> Result<Clicks> {
        let mut dbs = Vec::new();
        for days in RETENTION_DAYS {
            let options = Options {
                shards: 1,
                buffer_bytes: 4 << 20,
                buffer_rows: 64 << 10,
                // A day more, so that the oldest day shown is whole.
                retention: Some(Duration::from_secs(
                    (i64::from(days) + 1).unsigned_abs() * 86_400,
                )),
                retention_interval: Duration::from_secs(60 * 60),
                // Clicks have no text.
                templates_after: None,
                token_sets: false,
                word_index: false,
                id_fields: &[],
                ..Options::default()
            };
            let path = dir.join(format!("{days}d"));
            super::private_folder(&path).map_err(Error::internal)?;
            dbs.push((
                days,
                Talus::open_with(RealEnv, &path, options).map_err(talus)?,
            ));
        }
        Ok(Clicks { dbs })
    }

    /// The bytes of its files, as TalusDB remembers them.
    #[must_use]
    pub fn bytes(&self) -> i64 {
        count(self.dbs.iter().map(|(_, db)| db.stats().file_bytes).sum())
    }

    /// Store clicks.
    ///
    /// # Errors
    /// When the disk cannot be written.
    pub fn write(&self, clicks: &[Click]) -> Result<()> {
        for (days, db) in &self.dbs {
            let mut batch = WriteBatch::new();
            for c in clicks.iter().filter(|c| c.retention_days == *days) {
                push(&mut batch, c).map_err(talus)?;
            }
            if !batch.is_empty() {
                db.write(&batch).map_err(talus)?;
            }
        }
        Ok(())
    }

    /// Run `agg` on every database and give each bucket to `each`.
    fn aggregate(
        &self,
        agg: &Aggregate<'_>,
        mut each: impl FnMut(&talus::Bucket<'_>),
    ) -> Result<()> {
        for (_, db) in &self.dbs {
            let mut a = db.aggregator();
            db.aggregate(agg, &mut a).map_err(talus)?;
            for b in a.buckets() {
                each(&b);
            }
        }
        Ok(())
    }

    fn shares(&self, query: &Query<'_>, by: &str) -> Result<Vec<Share>> {
        let mut counts: HashMap<String, i64> = HashMap::new();
        self.aggregate(&Aggregate::count(*query).by_field(by), |b| {
            let name = match b.key {
                Key::Value(Value::Str(s)) => String::from_utf8_lossy(s).into_owned(),
                _ => String::new(),
            };
            *counts.entry(name).or_default() += count(b.count);
        })?;
        let mut shares: Vec<Share> = counts
            .into_iter()
            .map(|(name, clicks)| Share { name, clicks })
            .collect();
        shares.sort_by(|a, b| b.clicks.cmp(&a.clicks).then_with(|| a.name.cmp(&b.name)));
        shares.truncate(TOP);
        Ok(shares)
    }

    fn visitors(&self, query: &Query<'_>) -> Result<i64> {
        let mut seen = HashSet::new();
        self.aggregate(&Aggregate::count(*query).by_field("visitor"), |b| {
            if let Key::Value(Value::Int(v)) = b.key {
                seen.insert(v);
            }
        })?;
        Ok(i64::try_from(seen.len()).unwrap_or(i64::MAX))
    }
}

fn push(batch: &mut WriteBatch, c: &Click) -> talus::Result<()> {
    batch.push(c.at, c.link.to_string().as_bytes(), 0, b"")?;
    batch.field("owner", c.owner.to_string().as_str())?;
    batch.field("target", c.target)?;
    batch.field("visitor", c.visitor)?;
    for (key, value) in [
        ("country", c.country.as_str()),
        ("device", c.device),
        ("browser", &c.browser),
        ("referrer", &c.referrer),
    ] {
        if !value.is_empty() {
            batch.field(key, value)?;
        }
    }
    Ok(())
}

fn count(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The start of the first of `days` days ending today, and the end of
/// today, in seconds.
fn period(days: i32, now: i64) -> (i64, i64) {
    let end = (now.div_euclid(DAY_SECS) + 1) * DAY_SECS;
    (end - i64::from(days) * DAY_SECS, end)
}

fn range<'a>((start, end): (i64, i64)) -> Query<'a> {
    let nanos = |s: i64| s.max(0).unsigned_abs() * NANOS;
    Query::range(nanos(start), nanos(end))
}

/// Which day of the period starting at `start` a window is.
fn day_index(window: u64, start: i64) -> Option<usize> {
    let secs = i64::try_from(window / NANOS).ok()?;
    usize::try_from((secs - start).div_euclid(DAY_SECS)).ok()
}

impl ClickStats for Clicks {
    fn stats(&self, link: &LinkRow, days: i32, now: i64) -> Result<Stats> {
        let period = period(days, now);
        let source = link.id.to_string();
        let query = range(period).source(source.as_bytes());

        let mut per_day: Vec<Day> = (0..i64::from(days))
            .map(|i| Day {
                start: period.0 + i * DAY_SECS,
                clicks: 0,
            })
            .collect();
        self.aggregate(&Aggregate::count(query).window(DAY), |b| {
            if let Some(d) = day_index(b.window, period.0).and_then(|i| per_day.get_mut(i)) {
                d.clicks += count(b.count);
            }
        })?;

        let mut per_target: HashMap<i64, i64> = HashMap::new();
        self.aggregate(&Aggregate::count(query).by_field("target"), |b| {
            if let Key::Value(Value::Int(t)) = b.key {
                *per_target.entry(t).or_default() += count(b.count);
            }
        })?;
        let visitors = self.visitors(&query)?;
        let mut targets = Vec::with_capacity(per_target.len());
        let only_one = per_target.len() == 1;
        for (target_id, clicks) in per_target {
            let to_target = field("target").eq(target_id);
            let visitors = if only_one {
                visitors
            } else {
                self.visitors(&query.filter(&to_target))?
            };
            targets.push(TargetClicks {
                target_id,
                clicks,
                visitors,
            });
        }
        targets.sort_by_key(|t| (std::cmp::Reverse(t.clicks), t.target_id));

        Ok(Stats {
            clicks: per_day.iter().map(|d| d.clicks).sum(),
            visitors,
            days: per_day,
            referrers: self.shares(&query, "referrer")?,
            countries: self.shares(&query, "country")?,
            devices: self.shares(&query, "device")?,
            browsers: self.shares(&query, "browser")?,
            targets,
        })
    }

    fn recent(&self, links: &[i64], days: i32, now: i64) -> Result<Vec<Vec<i64>>> {
        let period = period(days, now);
        let n = usize::try_from(days).unwrap_or(0);
        let mut out = vec![vec![0; n]; links.len()];
        if links.is_empty() {
            return Ok(out);
        }
        let names: Vec<String> = links.iter().map(ToString::to_string).collect();
        let places: HashMap<&[u8], usize> = names
            .iter()
            .enumerate()
            .map(|(i, s)| (s.as_bytes(), i))
            .collect();
        let filter: Filter = source_in(&names);
        let agg = Aggregate::count(range(period).filter(&filter))
            .window(DAY)
            .by_source();
        self.aggregate(&agg, |b| {
            let Key::Source(s) = b.key else { return };
            let day = day_index(b.window, period.0);
            let cell = places
                .get(s)
                .and_then(|i| out.get_mut(*i))
                .and_then(|row| row.get_mut(day?));
            if let Some(c) = cell {
                *c += count(b.count);
            }
        })?;
        Ok(out)
    }

    fn total(&self, owners: &[i64], days: i32, now: i64) -> Result<i64> {
        let names: Vec<String> = owners.iter().map(ToString::to_string).collect();
        let filter = field("owner").is_in(names.iter().map(String::as_str));
        let mut total = 0;
        self.aggregate(
            &Aggregate::count(range(period(days, now)).filter(&filter)),
            |b| {
                total += count(b.count);
            },
        )?;
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;

    fn click(link: i64, days_ago: i64, visitor: i64) -> Click {
        Click {
            at: (NOW - days_ago * DAY_SECS).unsigned_abs() * NANOS,
            link,
            owner: 7,
            retention_days: 365,
            country: "ID".into(),
            device: "phone",
            visitor,
            ..Click::default()
        }
    }

    #[test]
    fn counts_by_day_and_field() {
        let dir = tempfile::tempdir().unwrap();
        let clicks = Clicks::open(dir.path()).unwrap();
        let mut other = click(1, 0, 2);
        // A click from before its owner changed how long to keep history.
        other.retention_days = 90;
        other.country = String::new();
        other.referrer = "news.example".into();
        other.target = 5;
        clicks
            .write(&[
                click(1, 0, 1),
                click(1, 0, 1),
                click(1, 2, 1),
                other,
                click(2, 1, 3),
                click(1, 40, 4),
            ])
            .unwrap();
        let link = LinkRow {
            id: 1,
            ..LinkRow::default()
        };
        let s = clicks.stats(&link, 30, NOW).unwrap();
        assert_eq!((s.clicks, s.visitors, s.days.len()), (4, 2, 30));
        assert_eq!(
            s.days
                .iter()
                .rev()
                .take(3)
                .map(|d| d.clicks)
                .collect::<Vec<_>>(),
            [3, 0, 1]
        );
        let share = |name: &str, clicks| Share {
            name: name.into(),
            clicks,
        };
        assert_eq!(s.countries, [share("ID", 3), share("", 1)]);
        assert_eq!(s.referrers, [share("", 3), share("news.example", 1)]);
        let t = |target_id, clicks, visitors| TargetClicks {
            target_id,
            clicks,
            visitors,
        };
        assert_eq!(s.targets, [t(0, 3, 1), t(5, 1, 1)]);
        assert_eq!(
            clicks.recent(&[2, 9, 1], 3, NOW).unwrap(),
            [[0, 1, 0], [0, 0, 0], [1, 0, 3]]
        );
        assert_eq!(clicks.total(&[8, 7], 30, NOW).unwrap(), 5);
        assert_eq!(clicks.total(&[8], 30, NOW).unwrap(), 0);
    }
}
