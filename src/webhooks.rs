//! Sends queued webhook messages, on a thread of its own.

use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use kakarot::Result;
use ureq::Agent;

use crate::data::guard;
use crate::domain::now;
use crate::usecase::ports::{Attempt, DueDelivery};
use crate::usecase::{Core, next_try, payload, sign};

/// How often retries are looked for.
const POLL: Duration = Duration::from_secs(15);
/// Messages sent at the same time.
const AT_ONCE: usize = 8;

enum Message {
    Wake,
    Stop,
}

/// Wakes the sender.
#[derive(Clone)]
pub struct Waker(SyncSender<Message>);

impl Waker {
    /// Look at the queue now. Never blocks.
    pub fn wake(&self) {
        // A full channel already has a wake-up in it.
        let _ = self.0.try_send(Message::Wake);
    }
}

/// The sender.
pub struct Webhooks {
    waker: Waker,
    receiver: Mutex<Option<Receiver<Message>>>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Default for Webhooks {
    fn default() -> Webhooks {
        let (sender, receiver) = sync_channel(2);
        Webhooks {
            waker: Waker(sender),
            receiver: Mutex::new(Some(receiver)),
            thread: Mutex::new(None),
        }
    }
}

impl Webhooks {
    /// What wakes it.
    #[must_use]
    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// Start sending.
    ///
    /// # Errors
    /// When the thread cannot start.
    pub fn start(&self, core: Arc<Core>) -> std::io::Result<()> {
        let receiver = self
            .receiver
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(receiver) = receiver {
            let thread = std::thread::Builder::new()
                .name("webhooks".to_owned())
                .spawn(move || run(&receiver, &core))?;
            *self.thread.lock().unwrap_or_else(PoisonError::into_inner) = Some(thread);
        }
        Ok(())
    }

    /// Finish what is being sent and stop. This blocks.
    pub fn stop(&self) {
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(t) = thread {
            let _ = self.waker.0.send(Message::Stop);
            let _ = t.join();
        }
    }
}

fn run(receiver: &Receiver<Message>, core: &Core) {
    let agent = guard::client(core.private_webhooks);
    loop {
        match receiver.recv_timeout(POLL) {
            Ok(Message::Wake) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
        }
        // More than one round may be due.
        loop {
            match send_due(core, &agent) {
                Ok(n) if n == AT_ONCE => {}
                Ok(_) => break,
                Err(e) => {
                    eprintln!("send webhooks: {e}");
                    break;
                }
            }
        }
    }
}

fn send_due(core: &Core, agent: &Agent) -> Result<usize> {
    let due = core.store.due(now(), i64::try_from(AT_ONCE).unwrap_or(1))?;
    let attempts: Vec<Attempt> = std::thread::scope(|s| {
        let sends: Vec<_> = due
            .iter()
            .map(|d| s.spawn(move || send(core, agent, d)))
            .collect();
        sends.into_iter().filter_map(|t| t.join().ok()).collect()
    });
    for a in &attempts {
        core.store.attempted(a, now())?;
    }
    Ok(due.len())
}

fn send(core: &Core, agent: &Agent, d: &DueDelivery) -> Attempt {
    let body = payload(core, d);
    let answer = agent
        .post(&d.url)
        .header("content-type", "application/json")
        .header("x-short-delivery", d.id.to_string())
        .header("x-short-signature", sign(&d.secret, now(), &body))
        .send(body);
    let (status, error) = match answer {
        Ok(r) if r.status().is_success() => (r.status().as_u16(), String::new()),
        Ok(r) => (
            r.status().as_u16(),
            format!("Error {}.", r.status().as_u16()),
        ),
        Err(ureq::Error::Timeout(_)) => (0, "It took longer than 10 seconds.".to_owned()),
        Err(ureq::Error::HostNotFound) => (0, "No public address was found.".to_owned()),
        Err(_) => (0, "It could not be reached.".to_owned()),
    };
    // A test is tried once: its result is what was asked for.
    let is_test = d.code.is_empty();
    let retry = !error.is_empty() && !is_test;
    Attempt {
        id: d.id,
        status: i32::from(status),
        next_at: if retry {
            next_try(d.attempts + 1, now())
        } else {
            None
        },
        error,
    }
}
