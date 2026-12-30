// Eyepiece v1 video-only link. Never accept a remote endpoint or export the
// simulator screen before the local receiver has acknowledged the format.
use super::{Fault, Stats};
use std::{
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpStream},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[cfg(not(windows))]
pub(super) fn helper() -> Option<PathBuf> {
    let root = std::env::current_exe()
        .ok()?
        .parent()?
        .parent()?
        .join("Helpers/DJI Goggles 3 SimView.app");
    root.is_dir().then_some(root)
}

#[cfg(windows)]
pub(super) fn adb_path() -> Option<PathBuf> {
    // Restrict lookup to the application and explicit SDK locations.
    // Avoid executable lookup in the working directory or a shell.
    let app = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let roots = [
        Some(app),
        std::env::var_os("ANDROID_HOME").map(PathBuf::from),
        std::env::var_os("ANDROID_SDK_ROOT").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(|v| PathBuf::from(v).join("Android/Sdk")),
    ];
    roots
        .into_iter()
        .flatten()
        .filter(|root| root.is_absolute())
        .map(|root| root.join("platform-tools/adb.exe"))
        .find(|exe| {
            exe.is_file()
                && exe.with_file_name("AdbWinApi.dll").is_file()
                && exe.with_file_name("AdbWinUsbApi.dll").is_file()
        })
}

fn goggles(text: &str) -> Option<&str> {
    let mut matches = text.lines().filter_map(|row| {
        let mut fields = row.split_whitespace();
        let serial = fields.next()?;
        if fields.next()? != "device"
            || serial.contains(':')
            || !serial
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        {
            return None;
        }
        fields
            .any(|f| {
                let v = f.to_ascii_lowercase();
                v.contains("e3t_zv902") || v.contains("goggles3")
            })
            .then_some(serial)
    });
    let one = matches.next()?;
    matches.next().is_none().then_some(one)
}
// All bridge calls, including cleanup during app shutdown, have deadlines.
fn adb(adb: &std::path::Path, args: &[&str]) -> Option<String> {
    let mut child = crate::engine::quiet(&mut Command::new(adb))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let out = child.wait_with_output().ok()?;
                return out
                    .status
                    .success()
                    .then(|| String::from_utf8_lossy(&out.stdout).into_owned());
            }
            Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}
struct Forward {
    adb: PathBuf,
    serial: String,
    port: u16,
}
impl Forward {
    fn new() -> Option<Self> {
        #[cfg(windows)]
        let path = adb_path()?;
        #[cfg(not(windows))]
        let path = helper()?.join("Contents/Resources/PlatformTools/adb");
        let list = adb(&path, &["devices", "-l"])?;
        let serial = goggles(&list)?.to_owned();
        // Ask ADB for a unique port. Don't replace another app's forwarding rule.
        let port = adb(&path, &["-s", &serial, "forward", "tcp:0", "tcp:42420"])?
            .trim()
            .parse()
            .ok()?;
        Some(Self {
            adb: path,
            serial,
            port,
        })
    }
}
impl Drop for Forward {
    fn drop(&mut self) {
        let _ = adb(
            &self.adb,
            &[
                "-s",
                &self.serial,
                "forward",
                "--remove",
                &format!("tcp:{}", self.port),
            ],
        );
    }
}
fn receive(reader: &mut impl Read, buf: &mut Vec<u8>) -> io::Result<u8> {
    let mut h = [0; 8];
    reader.read_exact(&mut h)?;
    let size = u32::from_le_bytes(h[4..].try_into().unwrap()) as usize;
    if h[..2] != *b"EP" || size > 4 << 20 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    buf.resize(size, 0);
    reader.read_exact(buf)?;
    Ok(h[2])
}
pub(super) struct Link {
    stream: TcpStream,
    read: Option<thread::JoinHandle<()>>,
    stats: Arc<Mutex<Stats>>,
    _forward: Option<Forward>,
}
impl Link {
    pub fn open(stats: Arc<Mutex<Stats>>) -> Result<Self, Fault> {
        // Require a rule for a single verified USB device. Never fall back to
        // a well-known localhost port that an unrelated process could claim.
        let forward = Forward::new().ok_or(Fault::Usb)?;
        Self::session(forward.port, stats, Some(forward)).map_err(|_| Fault::Usb)
    }
    fn session(port: u16, stats: Arc<Mutex<Stats>>, forward: Option<Forward>) -> io::Result<Self> {
        let mut stream = TcpStream::connect_timeout(
            &(Ipv4Addr::LOCALHOST, port).into(),
            Duration::from_secs(2),
        )?;
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.write_all(&[69, 80, 4, 0, 8, 0, 0, 0, 128, 7, 56, 4, 0, 100, 0, 0])?;
        let mut msg = vec![];
        let deadline = Instant::now() + Duration::from_secs(4);
        loop {
            if Instant::now() > deadline {
                return Err(io::ErrorKind::TimedOut.into());
            }
            if receive(&mut stream, &mut msg)? == 0x85
                && msg.len() == 12
                && msg[..4] == [1, 0, 0, 0]
            {
                break;
            }
        }
        stream.set_read_timeout(None)?;
        let mut rx = stream.try_clone()?;
        stats.lock().unwrap().connected = true;
        let state = stats.clone();
        let read = thread::spawn(move || {
            while let Ok(code) = receive(&mut rx, &mut msg) {
                if code != 0x84 || msg.len() != 40 {
                    continue;
                }
                let value = |i: usize| u64::from_le_bytes(msg[i..i + 8].try_into().unwrap());
                let (pts, start, end) = (value(0), value(8), value(16));
                if end >= start && end > 0 {
                    state.lock().unwrap().confirm(
                        pts,
                        (end - start) as f32 / 1000.,
                        u32::from_le_bytes(msg[36..].try_into().unwrap()),
                    );
                }
            }
            state.lock().unwrap().disconnected = true;
        });
        Ok(Self {
            stream,
            stats,
            read: Some(read),
            _forward: forward,
        })
    }
    pub fn frame(&mut self, bytes: &[u8], key: bool) -> Result<(), Fault> {
        let pts = self.stats.lock().unwrap().issue();
        let mut h = [0u8; 20];
        h[..4].copy_from_slice(&[69, 80, 1, key as u8]);
        h[4..8].copy_from_slice(&((bytes.len() + 12) as u32).to_le_bytes());
        h[8..16].copy_from_slice(&pts.to_le_bytes());
        self.stream
            .write_all(&h)
            .and_then(|_| self.stream.write_all(bytes))
            .map_err(|_| Fault::Usb)?;
        self.stats.lock().unwrap().sent(bytes.len());
        Ok(())
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
        if let Some(t) = self.read.take() {
            let _ = t.join();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_local_headset() {
        let a = "A1 device product:e3t_zv902\n";
        assert_eq!(goggles(a), Some("A1"));
        assert_eq!(goggles(&a.repeat(2)), None);
        assert_eq!(goggles("10.0.0.1:123 device product:goggles3"), None);
        assert_eq!(goggles("dev unauthorized product:goggles3"), None);
    }
    #[test]
    fn oversized_header() {
        assert!(receive(&mut &b"EP\x84\x00\xff\xff\xff\xff"[..], &mut vec![]).is_err());
    }
    #[test]
    fn real_loopback() {
        let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = server.local_addr().unwrap().port();
        let peer = thread::spawn(move || {
            let (mut client, _) = server.accept().unwrap();
            let mut b = vec![];
            assert_eq!(receive(&mut client, &mut b).unwrap(), 4);
            assert_eq!(b, [128, 7, 56, 4, 0, 100, 0, 0]);
            let mut hello = [0; 20];
            hello[..9].copy_from_slice(&[69, 80, 0x85, 0, 12, 0, 0, 0, 1]);
            client.write_all(&hello).unwrap();
            assert_eq!(receive(&mut client, &mut b).unwrap(), 1);
            assert_eq!(&b[12..], b"sample");
            let mut receipt = [0; 48];
            receipt[0..8].copy_from_slice(&[69, 80, 0x84, 0, 40, 0, 0, 0]);
            receipt[8..16].copy_from_slice(&b[0..8]);
            receipt[24..32].copy_from_slice(&5000u64.to_le_bytes());
            client.write_all(&receipt).unwrap();
            client.write_all(&receipt).unwrap();
        });
        let stats = Arc::new(Mutex::new(Stats::default()));
        let mut link = Link::session(port, stats.clone(), None).unwrap();
        link.frame(b"sample", true).unwrap();
        peer.join().unwrap();
        for _ in 0..100 {
            if stats.lock().unwrap().disconnected {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        drop(link);
        let v = stats.lock().unwrap();
        assert_eq!(v.received, 1);
        assert_eq!(v.ms, 5.);
    }
}
#[cfg(test)]
#[test]
fn pattern_to_eyepiece() {
    use super::codec;
    // Exercise the native encoder and framing against a bounded test peer.
    let server = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = server.local_addr().unwrap().port();
    let peer = thread::spawn(move || {
        let (mut client, _) = server.accept().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut body = vec![];
        assert_eq!(receive(&mut client, &mut body).unwrap(), 4);
        let mut hello = [0; 20];
        hello[..9].copy_from_slice(&[69, 80, 0x85, 0, 12, 0, 0, 0, 1]);
        client.write_all(&hello).unwrap();
        let mut bytes = vec![];
        for _ in 0..60 {
            assert_eq!(receive(&mut client, &mut body).unwrap(), 1);
            assert_eq!(&body[12..17], &[0, 0, 1, 9, 240]);
            bytes.extend_from_slice(&body[12..]);
            let mut receipt = [0; 48];
            receipt[..8].copy_from_slice(&[69, 80, 0x84, 0, 40, 0, 0, 0]);
            receipt[8..16].copy_from_slice(&body[..8]);
            receipt[24..32].copy_from_slice(&3000u64.to_le_bytes());
            client.write_all(&receipt).unwrap();
        }
        bytes
    });
    let stats = Arc::new(Mutex::new(Stats::default()));
    let mut link = Link::session(port, stats.clone(), None).unwrap();
    let mut encoder = codec::Encoder::new(100, 40_000_000).unwrap();
    let mut raw = vec![];
    let mut data = vec![];
    let mut sent = 0;
    let mut next = 0;
    let deadline = Instant::now() + Duration::from_secs(8);
    while sent < 60 && Instant::now() < deadline {
        let pattern = codec::Surface::pattern(next).unwrap();
        if encoder.submit(&pattern, 10000 * next as i64).unwrap() {
            next += 1;
        }
        while let Some(sample) = encoder.next().unwrap() {
            let key = codec::unit(&sample, &mut raw, &mut data).unwrap();
            link.frame(&data, key).unwrap();
            sent += 1;
            if sent == 60 {
                break;
            }
        }
        thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(sent, 60);
    let video = peer.join().unwrap();
    if let Some(path) = std::env::var_os("FPV_SIM_TEST_WIRE") {
        std::fs::write(path, video).unwrap();
    }
    for _ in 0..100 {
        if stats.lock().unwrap().disconnected {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    drop(link);
    let meter = stats.lock().unwrap();
    assert_eq!(meter.sent, 60);
    assert_eq!(meter.received, 60);
    assert_eq!(meter.ms, 3.);
}
