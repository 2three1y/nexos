use spin::Mutex;
use crate::serial;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low,      // Background logs, boot messages
    Normal,   // Standard shell output, screen changes
    High,     // Errors, alerts, notifications
}

#[derive(Clone, Copy)]
pub struct Announcement {
    pub priority: Priority,
    pub text: [u8; 120],
    pub len: u8,
}

const QUEUE_SIZE: usize = 32;

struct Queue {
    items: [Option<Announcement>; QUEUE_SIZE],
    head: usize,
    tail: usize,
}

static QUEUE_LOCK: Mutex<Queue> = Mutex::new(Queue {
    items: [None; QUEUE_SIZE],
    head: 0,
    tail: 0,
});

/// Queue an announcement for all accessibility backends
/// Fixed 120 bytes max, zero heap allocations, safe for bare-metal
pub fn announce(priority: Priority, text: &str) {
    let mut a = Announcement { priority, text: [b' '; 120], len: 0 };
    let n = text.len().min(120);
    a.text[..n].copy_from_slice(&text.as_bytes()[..n]);
    a.len = n as u8;

    let mut q = QUEUE_LOCK.lock();
    let tail = q.tail;
    q.items[tail] = Some(a);
    q.tail = (tail + 1) % QUEUE_SIZE;
    if q.tail == q.head {
        q.head = (q.head + 1) % QUEUE_SIZE; // Overwrite oldest if full
    }
}

/// Drain queued announcements out to backends. Called by the console after
/// each completed line.
pub fn drain() {
    loop {
        let next = {
            let mut q = QUEUE_LOCK.lock();
            if q.head == q.tail {
                None
            } else {
                let idx = q.head;
                let item = q.items[idx].take();
                q.head = (q.head + 1) % QUEUE_SIZE;
                item
            }
        };
        match next {
            Some(a) => backend_serial(&a),
            None => break,
        }
    }
}

/// Panic path only: release the queue lock if a panic interrupted it.
///
/// # Safety
/// Must only be called from the panic handler.
pub unsafe fn force_unlock() {
    QUEUE_LOCK.force_unlock();
}

fn backend_serial(a: &Announcement) {
    let text = core::str::from_utf8(&a.text[..a.len as usize]).unwrap_or("?");
    serial::write_str(text);
    serial::write_str("\n");
}
