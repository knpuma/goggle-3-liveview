//! One independent compressed-video source per pilot. The UI stores opaque
//! USB identities or rtsp://private-ip:port/path#adapter (fragment stays local).
use socket2::{Domain, Socket, Type};
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

mod dji;
#[cfg(target_os = "macos")]
#[path = "input/mac.rs"]
mod platform;
#[cfg(windows)]
#[path = "input/windows.rs"]
mod platform;
mod rtsp;

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}
fn timeout(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
    )
}
pub fn devices() -> Vec<(String, String)> {
    platform::devices()
}
pub fn adapters() -> Vec<(String, String)> {
    platform::adapters()
}
pub fn valid_endpoint(id: &str) -> bool {
    rtsp::endpoint(id).is_ok()
}

pub fn stream(id: &str, mut sink: impl Write, stop: Arc<AtomicBool>) -> Result<(), String> {
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let result = if let Some(device) = id.strip_prefix("dji:") {
        platform::usb(device, &mut sink, &stop)
    } else {
        rtsp::stream(id, &mut sink, &stop)
    };
    if stop.load(Ordering::Acquire) {
        Ok(())
    } else {
        result.map_err(|e| e.to_string())
    }
}

#[cfg(test)]
#[test]
fn discovery_and_unknown_device() {
    for (id, label) in devices() {
        assert!(id.starts_with("dji:") && !label.is_empty());
    }
    for (id, _) in adapters() {
        assert!(valid_endpoint(&format!("rtsp://192.168.42.1/#{id}")));
    }
    assert!(stream("dji:invalid", Vec::new(), Arc::new(AtomicBool::new(false))).is_err());
}
