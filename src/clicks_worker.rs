//! Stores clicks away from the redirects: they put each one in a queue,
//! and one thread writes them in batches to TalusDB and to the totals in
//! SQLite.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::data::clicks::{Click, Clicks};
use crate::data::store::Db;
use crate::domain::now;

/// Clicks that may wait. A full queue drops new ones, so a slow disk
/// never slows a redirect.
const QUEUE: usize = 64 * 1024;
/// The most clicks written at once.
const BATCH: usize = 4096;
/// The longest a click waits to be written.
const DELAY: Duration = Duration::from_millis(500);

enum Message {
    Click(Box<Click>),
    /// Write everything before this, then answer.
    Flush(SyncSender<()>),
    Stop,
}

/// The way into the queue.
pub struct ClickQueue {
    sender: SyncSender<Message>,
    dropped: AtomicU64,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl ClickQueue {
    /// Start the thread. `milestone` is called when a webhook delivery
    /// was queued.
    ///
    /// # Errors
    /// When the thread cannot start.
    pub fn start(
        clicks: Arc<Clicks>,
        db: Arc<Db>,
        milestone: impl Fn() + Send + 'static,
    ) -> std::io::Result<ClickQueue> {
        let (sender, receiver) = sync_channel(QUEUE);
        let thread = std::thread::Builder::new()
            .name("clicks".to_owned())
            .spawn(move || run(&receiver, &clicks, &db, &milestone))?;
        Ok(ClickQueue {
            sender,
            dropped: AtomicU64::new(0),
            thread: Mutex::new(Some(thread)),
        })
    }

    /// Queue a click. Never blocks.
    pub fn push(&self, click: Click) {
        if self
            .sender
            .try_send(Message::Click(Box::new(click)))
            .is_err()
        {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Clicks dropped because the queue was full, or its thread is gone.
    #[must_use]
    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Wait until every click queued before this is stored. This blocks.
    pub fn flush(&self) {
        let (done, wait) = sync_channel(1);
        if self.sender.send(Message::Flush(done)).is_ok() {
            let _ = wait.recv();
        }
    }

    /// Store what is queued and stop the thread. This blocks.
    pub fn stop(&self) {
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(t) = thread {
            let _ = self.sender.send(Message::Stop);
            let _ = t.join();
        }
    }
}

fn run(receiver: &Receiver<Message>, clicks: &Clicks, db: &Db, milestone: &dyn Fn()) {
    let mut batch: Vec<Click> = Vec::with_capacity(BATCH);
    let mut due = Instant::now();
    loop {
        let wait = if batch.is_empty() {
            Duration::from_secs(3600)
        } else {
            due.saturating_duration_since(Instant::now())
        };
        let (mut answer, mut stop) = (None, false);
        match receiver.recv_timeout(wait) {
            Ok(Message::Click(c)) => {
                if batch.is_empty() {
                    due = Instant::now() + DELAY;
                }
                batch.push(*c);
                if batch.len() < BATCH {
                    continue;
                }
            }
            Ok(Message::Flush(done)) => answer = Some(done),
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => stop = true,
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !batch.is_empty() {
            store(&batch, clicks, db, milestone);
            batch.clear();
        }
        if let Some(a) = answer {
            let _ = a.send(());
        }
        if stop {
            return;
        }
    }
}

fn store(batch: &[Click], clicks: &Clicks, db: &Db, milestone: &dyn Fn()) {
    if let Err(e) = clicks.write(batch) {
        eprintln!("store click history: {e}");
    }
    let mut totals: HashMap<i64, i64> = HashMap::new();
    for c in batch {
        *totals.entry(c.link).or_default() += 1;
    }
    let totals: Vec<(i64, i64)> = totals.into_iter().collect();
    match db.add_clicks(&totals, now()) {
        Ok(true) => milestone(),
        Ok(false) => {}
        Err(e) => eprintln!("store click totals: {e}"),
    }
}
