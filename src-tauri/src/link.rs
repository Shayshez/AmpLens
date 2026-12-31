//! How AmpLens talks to the unit: USB MIDI (FM9, Axe-Fx III) or the FM3's USB serial port.
//!
//! The FM3 doesn't show up as a MIDI device. It connects as a serial port and speaks the
//! same SysEx over it. Unlike MIDI, that port can't be shared: on Windows only one program
//! can open it, and on a Mac FM3-Edit loses its connection when another program reads it.
//! So AmpLens uses the FM3 only while FM3-Edit is closed, and lets go as soon as it opens.

use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::Duration;

/// Fractal Audio's USB vendor ID, and the FM3's product ID (seen in testers' recordings).
pub const FRACTAL_VID: u16 = 0x2466;
pub const FM3_PID: u16 = 0x8011;

/// Splits a serial byte stream into complete SysEx messages (F0 ... F7).
#[derive(Default)]
pub struct SysexFramer {
    buf: Vec<u8>,
    inside: bool,
}

impl SysexFramer {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for &b in bytes {
            if b == 0xF0 {
                self.buf.clear();
                self.buf.push(b);
                self.inside = true;
            } else if self.inside {
                self.buf.push(b);
                if b == 0xF7 {
                    out.push(std::mem::take(&mut self.buf));
                    self.inside = false;
                } else if self.buf.len() > 65_536 {
                    // Not a message we understand: drop it.
                    self.buf.clear();
                    self.inside = false;
                }
            }
        }
        out
    }
}

/// A USB serial port that looks like an FM3, if one is plugged in.
pub fn find_fm3_port() -> Option<String> {
    let ports = serialport::available_ports().ok()?;
    let mut found: Vec<String> = ports
        .into_iter()
        .filter(|p| matches!(&p.port_type, serialport::SerialPortType::UsbPort(u) if u.vid == FRACTAL_VID && u.pid == FM3_PID))
        .map(|p| p.port_name)
        .collect();
    // On a Mac each port appears twice; the /dev/cu.* one is the one to open.
    found.sort_by_key(|n| !n.contains("/cu."));
    found.into_iter().next()
}

pub fn serial_port_present(name: &str) -> bool {
    serialport::available_ports().map(|ports| ports.iter().any(|p| p.port_name == name)).unwrap_or(false)
}

/// Is FM3-Edit running? (It needs the FM3's port to itself.)
pub fn fm3_edit_running() -> bool {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("pgrep")
            .args(["-f", "FM3-Edit.app/Contents/MacOS/"])
            .output()
            .map(|o| o.status.success() && !o.stdout.is_empty())
            .unwrap_or(false)
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq FM3-Edit.exe", "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("fm3-edit.exe"))
            .unwrap_or(false)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        false
    }
}

/// An open FM3 serial connection. Complete SysEx messages arrive on the channel given to
/// `open`; dropping the connection stops the reader and closes the port.
pub struct SerialLink {
    port: Box<dyn serialport::SerialPort>,
    stop: Arc<AtomicBool>,
}

impl SerialLink {
    pub fn open(name: &str, tx: mpsc::Sender<Vec<u8>>) -> Result<Self, String> {
        let port = serialport::new(name, 115_200)
            .timeout(Duration::from_millis(50))
            .open()
            .map_err(|e| format!("Could not open the FM3 ({e}). Is FM3-Edit open? Close it to use AmpLens with the FM3."))?;
        let mut reader = port.try_clone().map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let stop_reader = stop.clone();
        thread::spawn(move || {
            let mut framer = SysexFramer::default();
            let mut buf = [0u8; 4096];
            while !stop_reader.load(Ordering::Relaxed) {
                match reader.read(&mut buf) {
                    Ok(0) => {}
                    Ok(n) => {
                        for msg in framer.push(&buf[..n]) {
                            if tx.send(msg).is_err() {
                                return;
                            }
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {}
                    Err(_) => return, // unplugged
                }
            }
        });
        Ok(SerialLink { port, stop })
    }

    pub fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.port.write_all(bytes).and_then(|_| self.port.flush()).map_err(|e| e.to_string())
    }
}

impl Drop for SerialLink {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_sysex_from_a_byte_stream() {
        let mut f = SysexFramer::default();
        // A message split across reads, with stray bytes before it.
        assert!(f.push(&[0x01, 0x02, 0xF0, 0x00, 0x01]).is_empty());
        let out = f.push(&[0x74, 0x11, 0x0C, 0x01, 0x19, 0xF7, 0xF0, 0x00]);
        assert_eq!(out, vec![vec![0xF0, 0x00, 0x01, 0x74, 0x11, 0x0C, 0x01, 0x19, 0xF7]]);
        // A new F0 before F7 starts over.
        let out = f.push(&[0x05, 0xF0, 0x7E, 0xF7]);
        assert_eq!(out, vec![vec![0xF0, 0x7E, 0xF7]]);
    }

    /// Talks to a fake FM3 on a virtual serial port: run with AMPLENS_TEST_PORT set to one
    /// end of a `socat pty,raw,echo=0 pty,raw,echo=0` pair, with a responder on the other.
    #[test]
    #[ignore]
    fn talks_to_a_serial_unit() {
        let Ok(path) = std::env::var("AMPLENS_TEST_PORT") else { return };
        let (tx, rx) = mpsc::channel();
        let mut link = SerialLink::open(&path, tx).unwrap();
        link.send(&[0xF0, 0x00, 0x01, 0x74, 0x11, 0x0C, 0x7F, 0x67, 0xF7]).unwrap();
        let reply = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(reply, vec![0xF0, 0x00, 0x01, 0x74, 0x11, 0x0C, 0x01, 0x19, 0xF7]);
        drop(link);
    }
}
