//! The console: one `print!` that writes to the VGA screen and queues every
//! completed line for accessibility announcements (`a11y`). Serial output for
//! screen readers comes only from `a11y::drain()`, so each line is spoken once
//! and never chopped into fragments.

use crate::{a11y, vga};
use core::fmt::{self, Write};
use spin::Mutex;

/// Longest line buffered. Longer output is announced in chunks of this size.
const LINE_MAX: usize = 120;

struct LineBuf {
    buf: [u8; LINE_MAX],
    len: usize,
}

static LINE: Mutex<LineBuf> = Mutex::new(LineBuf {
    buf: [0; LINE_MAX],
    len: 0,
});

impl LineBuf {
    /// Announce the buffered text (if any), then drain the queue to serial.
    fn flush(&mut self) {
        if self.len > 0 {
            let text = core::str::from_utf8(&self.buf[..self.len]).unwrap_or("?");
            a11y::announce(a11y::Priority::Normal, text);
            self.len = 0;
        }
        a11y::drain();
    }

    fn push(&mut self, b: u8) {
        if self.len == LINE_MAX {
            self.flush();
        }
        self.buf[self.len] = b;
        self.len += 1;
    }
}

/// Feed screen text into the line buffer. A newline completes a line.
fn feed(s: &str) {
    let mut line = LINE.lock();
    for b in s.bytes() {
        match b {
            b'\n' => line.flush(),
            0x08 => line.len = line.len.saturating_sub(1),
            _ => line.push(b),
        }
    }
}

struct Mirror;

impl Write for Mirror {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        vga::WRITER.lock().write_str(s)?;
        feed(s);
        Ok(())
    }
}

#[doc(hidden)]
pub fn _print(args: fmt::Arguments) {
    crate::cpu::interrupts::without_interrupts(|| {
        let _ = Mirror.write_fmt(args);
    });
}

pub fn colored(color: vga::Color, args: fmt::Arguments) {
    crate::cpu::interrupts::without_interrupts(|| {
        vga::WRITER.lock().set_color(color);
        let _ = Mirror.write_fmt(args);
        vga::WRITER.lock().reset_color();
    });
}

/// Announce any partially buffered line now (for example a prompt that has no
/// trailing newline) and drain the queue to serial, without waiting for Enter.
pub fn flush_line() {
    crate::cpu::interrupts::without_interrupts(|| {
        LINE.lock().flush();
    });
}

pub fn clear() {
    crate::cpu::interrupts::without_interrupts(|| {
        vga::WRITER.lock().clear();
        LINE.lock().len = 0;
        // Plain phrase only: no ANSI escapes, so a screen reader reads nothing odd.
        a11y::announce(a11y::Priority::Normal, "screen cleared");
        a11y::drain();
    });
}

/// Panic path only: release console locks a panic may have interrupted.
///
/// # Safety
/// Must only be called from the panic handler, where no other code can run.
pub unsafe fn force_unlock_for_panic() {
    LINE.force_unlock();
    a11y::force_unlock();
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => ($crate::console::_print(format_args!($($arg)*)));
}

#[macro_export]
macro_rules! println {
    () => ($crate::print!("\n"));
    ($($arg:tt)*) => ($crate::print!("{}\n", format_args!($($arg)*)));
}

/// Boot log line: "[ ok ] message" with a green tag on screen.
#[macro_export]
macro_rules! ok {
    ($($arg:tt)*) => {{
        $crate::console::colored($crate::vga::Color::LightGreen, format_args!("[ ok ] "));
        $crate::println!($($arg)*);
    }};
}
