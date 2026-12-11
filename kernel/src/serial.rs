//! COM1 serial port (0x3F8, 115200 8N1).
//!
//! Every character the kernel prints to the screen is mirrored here, so a
//! screen reader attached to a serial console reads exactly what is on screen.
//! Received bytes raise IRQ4 and are fed to the shell like key presses.

use spin::Mutex;
use uart_16550::SerialPort;
use crate::cpu::port::Port;

pub static COM1: Mutex<SerialPort> = Mutex::new(unsafe { SerialPort::new(0x3F8) });

pub fn init() {
    COM1.lock().init(); // also enables the "data received" interrupt
}

/// Write text to serial as clean ASCII for terminals (Braille displays included).
/// `\n` becomes `\r\n`; tab becomes a space; backspace is sent as BS SP BS;
/// any other byte outside printable ASCII becomes '?' so no UTF-8 or stray
/// control codes reach the terminal. send_raw waits for the transmit register,
/// so each byte has left the UART before this returns.
pub fn write_str(s: &str) {
    let mut port = COM1.lock();
    for b in s.bytes() {
        match b {
            b'\n' => {
                port.send_raw(b'\r');
                port.send_raw(b'\n');
            }
            b'\t' => port.send_raw(b' '),
            0x08 => {
                port.send_raw(0x08);
                port.send_raw(b' ');
                port.send_raw(0x08);
            }
            0x20..=0x7e => port.send_raw(b),
            _ => port.send_raw(b'?'),
        }
    }
}

/// Non-blocking read of one received byte, if any (called from IRQ4).
pub fn try_read() -> Option<u8> {
    let mut lsr: Port<u8> = Port::new(0x3F8 + 5);
    let mut data: Port<u8> = Port::new(0x3F8);
    unsafe {
        if lsr.read() & 1 != 0 {
            Some(data.read())
        } else {
            None
        }
    }
}
