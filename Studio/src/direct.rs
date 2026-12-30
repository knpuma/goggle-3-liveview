//! Copy complete Annex B pictures from a DJI feed to an MP4 muxer.
//! Capture never waits for the disk, a pipe to the muxer, or an encoder.
use crate::engine::{Feed, Res, Work, decoder, err, output};
use std::{
    io::Write,
    path::PathBuf,
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU8, AtomicUsize, Ordering::*},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};

const START: &[u8] = &[0, 0, 0, 1];
const MAX_FRAME: usize = 4 * 1024 * 1024;
const MAX_PENDING: usize = 8 * 1024 * 1024;
const WAITING: u8 = 0;
const COPYING: u8 = 1;
const OVERFLOW: u8 = 2;

#[derive(Default)]
pub(crate) struct Tap(Mutex<Option<Stream>>);

#[derive(Default)]
struct Stream {
    // A start code may straddle any two USB reads.
    zeros: usize,
    partial: Vec<u8>,
    started: bool,
    headers: Headers,
    output: Option<Output>,
}

#[derive(Clone, Default, PartialEq)]
struct Headers {
    sps: Arc<[u8]>,
    pps: Arc<[u8]>,
}
impl Headers {
    fn ready(&self) -> bool {
        !self.sps.is_empty() && !self.pps.is_empty()
    }
}

struct Picture {
    at: Instant,
    key: bool,
    headers: Headers,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Session {
    status: AtomicU8,
    queued: AtomicUsize,
}
struct Output {
    session: Arc<Session>,
    sender: SyncSender<Picture>,
    current: Option<Picture>,
}

impl Output {
    fn send(&mut self) -> bool {
        let Some(picture) = self.current.take() else {
            return true;
        };
        let size = picture.bytes.len();
        if self.session.queued.fetch_add(size, Relaxed) + size > MAX_PENDING
            || self.sender.try_send(picture).is_err()
        {
            self.session.queued.fetch_sub(size, Relaxed);
            return false;
        }
        true
    }
}

impl Stream {
    fn fail(&mut self) {
        if let Some(out) = self.output.take() {
            out.session.status.store(OVERFLOW, Release);
        }
    }

    fn unit(&mut self) {
        let n = &self.partial;
        if n.len() < 2 || n[0] & 128 != 0 {
            return;
        }
        let kind = n[0] & 31;
        // first_mb_in_slice == 0 has an Exp-Golomb prefix of 1.
        let first = matches!(kind, 1 | 5) && n[1] & 128 != 0;
        if kind == 7 || kind == 8 {
            if n.len() > 4096 {
                self.headers = Headers::default();
                return;
            }
            if kind == 7 {
                self.headers.sps = n.as_slice().into();
            } else {
                self.headers.pps = n.as_slice().into();
            }
            return;
        }
        let Some(out) = &mut self.output else { return };
        if !matches!(kind, 1 | 5) || !self.headers.ready() {
            return;
        }
        if first {
            out.current = Some(Picture {
                at: Instant::now(),
                key: kind == 5,
                headers: self.headers.clone(),
                bytes: Vec::with_capacity(n.len() + START.len()),
            });
        }
        if let Some(picture) = &mut out.current {
            if picture.bytes.len() + START.len() + n.len() > MAX_FRAME {
                self.fail();
                return;
            }
            picture.bytes.extend_from_slice(START);
            picture.bytes.extend_from_slice(n);
        }
    }

    fn append(&mut self, data: &[u8]) {
        for &b in data {
            if b == 1 && self.zeros >= 2 {
                self.unit();
                self.partial.clear();
                self.started = true;
                self.zeros = 0;
                if self.output.is_none() && self.headers.ready() {
                    return;
                }
                continue;
            }
            if b == 0 {
                self.zeros = (self.zeros + 1).min(MAX_FRAME);
                continue;
            }
            if self.started {
                if self.partial.len() + self.zeros >= MAX_FRAME {
                    self.fail();
                    self.partial.clear();
                    self.started = false;
                } else {
                    if self.zeros > 0 {
                        self.partial.resize(self.partial.len() + self.zeros, 0);
                    }
                    self.partial.push(b);
                    // Release the previous picture as soon as the next
                    // boundary is known, without waiting another full frame.
                    if self.partial.len() <= 2 {
                        let kind = self.partial[0] & 31;
                        let boundary = match kind {
                            6..=11 => self.partial.len() == 1,
                            1 | 5 => self.partial.len() == 2 && b & 128 != 0,
                            _ => false,
                        };
                        if boundary && self.output.as_mut().is_some_and(|out| !out.send()) {
                            self.fail();
                        }
                    }
                }
            }
            self.zeros = 0;
        }
    }
}

impl Tap {
    pub fn connect(&self) {
        *self.0.lock().unwrap() = Some(Stream::default());
    }
    pub fn disconnect(&self) {
        self.0.lock().unwrap().take();
    }
    pub fn push(&self, bytes: &[u8]) {
        let mut tap = self.0.lock().unwrap();
        if let Some(stream) = tap.as_mut() {
            // Cache stream initialization even if the goggles only send it once.
            if stream.output.is_none() && stream.headers.ready() {
                return;
            }
            stream.append(bytes);
        }
    }
    #[cfg(any(test, feature = "ui-check"))]
    pub fn eof(&self) {
        // Only a finite fixture is known to end on a complete picture.
        if let Some(mut stream) = self.0.lock().unwrap().take() {
            stream.unit();
            if stream.output.as_mut().is_some_and(|o| !o.send()) {
                stream.fail();
            }
        }
    }
    pub fn status(&self) -> Option<bool> {
        let tap = self.0.lock().unwrap();
        let state = &tap.as_ref()?.output.as_ref()?.session;
        Some(state.status.load(Acquire) == COPYING)
    }
    fn detach(&self, session: &Arc<Session>) {
        if let Some(stream) = self.0.lock().unwrap().as_mut()
            && stream
                .output
                .as_ref()
                .is_some_and(|o| Arc::ptr_eq(&o.session, session))
        {
            stream.output = None;
            stream.partial = Vec::new();
            stream.started = false;
            stream.zeros = 0;
        }
    }
}

pub(crate) fn record(feed: &Arc<Feed>, name: &str, minutes: u32) -> Option<Work> {
    // A decoder can read the entire probe window at startup. At low bitrates
    // this may contain hundreds of tiny frames, especially on Windows.
    // The byte budget above is still enforced independently per recording.
    let (sender, rx) = mpsc::sync_channel(512);
    let session = Arc::new(Session::default());
    {
        let mut tap = feed.direct.0.lock().unwrap();
        let stream = tap.as_mut()?;
        if stream.output.is_some() {
            return Some(Work::start(|_| Err("H.264 · REC".into())));
        }
        if stream.headers.ready() {
            stream.partial.clear();
            stream.started = false;
            stream.zeros = 0;
        }
        stream.output = Some(Output {
            session: session.clone(),
            sender,
            current: None,
        });
    }
    let feed = feed.clone();
    let name = name.to_owned();
    Some(Work::start(move |stop| {
        let result = run(&name, minutes, &session, rx, || {
            if stop.load(Acquire) {
                feed.direct.detach(&session);
            }
        });
        feed.direct.detach(&session);
        result
    }))
}

fn run(
    name: &str,
    minutes: u32,
    session: &Session,
    rx: Receiver<Picture>,
    mut poll: impl FnMut(),
) -> Res<()> {
    let mut clip: Option<Clip> = None;
    let limit = Duration::from_secs(u64::from(minutes) * 60);
    loop {
        poll();
        let picture = match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(picture) => picture,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(_) => continue,
        };
        session.queued.fetch_sub(picture.bytes.len(), Relaxed);
        if let Some(current) = &clip {
            let change = current.headers != picture.headers;
            let split = minutes > 0 && picture.at.duration_since(current.start) >= limit;
            if change || (split && picture.key) {
                clip.take().unwrap().finish()?;
                let _ = session
                    .status
                    .compare_exchange(COPYING, WAITING, AcqRel, Acquire);
            }
        }
        if clip.is_none() {
            if !picture.key {
                continue;
            }
            clip = Some(Clip::open(name, &picture)?);
            let _ = session
                .status
                .compare_exchange(WAITING, COPYING, AcqRel, Acquire);
        }
        clip.as_mut().unwrap().write(&picture.bytes)?;
    }
    if let Some(c) = clip {
        c.finish()?;
    }
    match session.status.load(Acquire) {
        COPYING => Ok(()),
        OVERFLOW => Err("H.264 · Cola llena / Buffer full".into()),
        _ => Err("H.264 · Sin fotograma clave / No keyframe".into()),
    }
}

struct Clip {
    mux: Child,
    _resource: crate::health::Child,
    tmp: PathBuf,
    path: PathBuf,
    start: Instant,
    headers: Headers,
}
impl Clip {
    fn open(name: &str, picture: &Picture) -> Res<Self> {
        let path = output(name, "mp4")?;
        let tmp = path.with_extension("partial");
        if path.try_exists().map_err(err)? || tmp.try_exists().map_err(err)? {
            return Err("MP4 · Archivo existente / File exists".into());
        }
        // The H.264 parser reads timing from the SPS. 60 Hz is the same
        // fallback used for DJI replays with no timing metadata.
        let mux = decoder()?
            .args([
                "-abort_on",
                "empty_output",
                "-threads",
                "1",
                "-probesize",
                "262144",
                "-analyzeduration",
                "100000",
                "-framerate",
                "60",
                "-f",
                "h264",
                "-i",
                "pipe:0",
                "-an",
                "-c:v",
                "copy",
                "-f",
                "mp4",
                "-n",
            ])
            .arg(&tmp)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(err)?;
        let _resource = crate::health::child(mux.id());
        let mut clip = Self {
            mux,
            _resource,
            tmp,
            path,
            start: picture.at,
            headers: picture.headers.clone(),
        };
        for unit in [&picture.headers.sps, &picture.headers.pps] {
            clip.write(START)?;
            clip.write(unit)?;
        }
        Ok(clip)
    }
    fn write(&mut self, bytes: &[u8]) -> Res<()> {
        self.mux
            .stdin
            .as_mut()
            .unwrap()
            .write_all(bytes)
            .map_err(err)
    }
    fn finish(mut self) -> Res<()> {
        drop(self.mux.stdin.take());
        if !self.mux.wait().map_err(err)?.success() {
            return Err("MP4 · H.264".into());
        }
        std::fs::rename(&self.tmp, &self.path).map_err(err)
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        drop(self.mux.stdin.take());
        let _ = self.mux.wait();
        let _ = std::fs::remove_file(&self.tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{self, Profile};

    fn subscribe() -> (Stream, Receiver<Picture>, Arc<Session>) {
        let session = Arc::new(Session::default());
        let (sender, rx) = mpsc::sync_channel(2);
        let stream = Stream {
            output: Some(Output {
                session: session.clone(),
                sender,
                current: None,
            }),
            ..Default::default()
        };
        (stream, rx, session)
    }

    #[test]
    fn split_prefix_and_multi_slice() {
        let (mut stream, rx, _) = subscribe();
        let data = [
            0, 0, 1, 7, 3, 0, 0, 0, 1, 8, 7, 0, 0, 1, 5, 128, 3, 0, 0, 1, 5, 32, 1, 0, 0, 1, 1,
            128, 4, 0, 0, 3, 1, 0, 0, 1, 1, 128, 5, 0, 0, 1,
        ];
        for &byte in &data {
            stream.append(&[byte]);
        }
        let idr = rx.try_recv().unwrap();
        assert!(idr.key);
        assert_eq!(&*idr.headers.sps, &[7, 3]);
        assert_eq!(&*idr.headers.pps, &[8, 7]);
        assert_eq!(idr.bytes, [0, 0, 0, 1, 5, 128, 3, 0, 0, 0, 1, 5, 32, 1]);
        let next = rx.try_recv().unwrap();
        assert!(!next.key);
        assert_eq!(next.bytes, [0, 0, 0, 1, 1, 128, 4, 0, 0, 3, 1]);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn stalled_muxer_detaches_instead_of_blocking_input() {
        let (mut stream, rx, state) = subscribe();
        stream.append(&[0, 0, 1, 7, 3, 0, 0, 1, 8, 7]);
        for _ in 0..10 {
            stream.append(&[0, 0, 1, 5, 128]);
        }
        assert!(stream.output.is_none());
        assert_eq!(state.status.load(Acquire), OVERFLOW);
        assert_eq!(rx.try_iter().count(), 2);
    }

    #[test]
    fn late_subscription_uses_cached_headers_and_flushes_at_first_slice() {
        let feed = Feed::default();
        feed.direct.connect();
        feed.direct
            .push(&[0, 0, 1, 7, 2, 0, 0, 1, 8, 7, 0, 0, 1, 1, 128, 4]);
        let (mut stream, rx, state) = subscribe();
        feed.direct.0.lock().unwrap().as_mut().unwrap().output = stream.output.take();
        feed.direct.push(&[0, 0, 1, 5, 128, 3, 0, 0, 1, 1, 128]);
        feed.direct.detach(&state);
        let pic = rx.try_recv().unwrap();
        assert!(pic.key && pic.headers.ready());
        assert_eq!(pic.bytes, [0, 0, 0, 1, 5, 128, 3]);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn old_subscription_cannot_detach_a_reconnected_input() {
        let (stream, _, _) = subscribe();
        let tap = Tap(Mutex::new(Some(stream)));
        tap.detach(&Arc::new(Session::default()));
        assert_eq!(tap.status(), Some(false));
    }

    #[test]
    fn no_keyframe_does_not_report_success() {
        let f = Arc::new(Feed::default());
        assert!(record(&f, "NoInput", 0).is_none());
        f.direct.connect();
        f.direct
            .push(&[0, 0, 1, 7, 2, 0, 0, 1, 8, 7, 0, 0, 1, 1, 128]);
        let w = record(&f, "NoKey", 0).unwrap();
        assert_eq!(f.direct_status(), Some(false));
        f.direct.push(&[0, 0, 1, 1, 128, 0, 0, 1, 1, 128, 0, 0, 1]);
        w.stop();
        assert!(w.join().unwrap_err().contains("No keyframe"));
        assert_eq!(f.direct_status(), None);
    }

    #[test]
    #[ignore = "requires bundled FFmpeg, four 150-frame H.264 fixtures and empty FPV_TEST_DIR"]
    fn four_streams() {
        let dir = std::env::var("FPV_FIXTURES").unwrap();
        let root = PathBuf::from(std::env::var_os("FPV_TEST_DIR").unwrap());
        let p = Profile {
            direct: true,
            ..Default::default()
        };
        let mut jobs = Vec::new();
        for i in 1..=4 {
            let f = Arc::new(Feed::default());
            let playback = engine::connect(format!("demo:{dir}/channel-{i}.h264"), f.clone(), p);
            let capture = engine::record(
                vec![f.clone()],
                p,
                format!("Direct-{i}"),
                Default::default(),
            );
            assert!(f.direct_status().is_some());
            jobs.push((playback, capture, f));
        }
        for (playback, capture, f) in jobs {
            playback.join().unwrap();
            capture.stop();
            capture.join().unwrap();
            assert_eq!(f.count.load(Relaxed), 150);
        }
        let mut files = std::fs::read_dir(root)
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|f| {
                f.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("Direct-")
            })
            .collect::<Vec<_>>();
        files.sort();
        assert_eq!(files.len(), 4);
        for f in files {
            assert_eq!(f.extension().unwrap(), "mp4");
            let samples = crate::benchmark::samples(&f).unwrap();
            println!(
                "{}: {samples} H.264 frames copied",
                f.file_name().unwrap().to_string_lossy()
            );
            assert_eq!(samples, 150);
        }
    }

    #[test]
    #[ignore = "requires bundled FFmpeg, 150-frame H.264 fixture and empty FPV_TEST_DIR"]
    fn start_mid_gop_and_roll_on_idr() {
        let root = PathBuf::from(std::env::var_os("FPV_TEST_DIR").unwrap());
        let input = PathBuf::from(std::env::var_os("FPV_FIXTURES").unwrap()).join("channel-1.h264");
        let bytes = std::fs::read(input).unwrap();
        let (tx, rx) = mpsc::sync_channel(180);
        let state = Arc::new(Session::default());
        let mut stream = Stream {
            output: Some(Output {
                session: state.clone(),
                sender: tx,
                current: None,
            }),
            ..Default::default()
        };
        stream.append(&bytes);
        stream.unit();
        assert!(stream.output.as_mut().unwrap().send());
        drop(stream);
        let (tx2, rx2) = mpsc::sync_channel(180);
        let mut count = 0;
        for (i, mut p) in rx.into_iter().enumerate() {
            count += 1;
            if i < 7 {
                state.queued.fetch_sub(p.bytes.len(), Relaxed);
                continue;
            }
            if i >= 38 {
                p.at += Duration::from_secs(60);
            }
            tx2.send(p).unwrap();
        }
        drop(tx2);
        assert_eq!(count, 150);
        run("Split", 1, &state, rx2, || {}).unwrap();
        let mut files = std::fs::read_dir(root)
            .unwrap()
            .map(|f| f.unwrap().path())
            .filter(|f| {
                f.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("Split-")
            })
            .collect::<Vec<_>>();
        files.sort();
        let counts = files
            .iter()
            .map(|f| crate::benchmark::samples(f).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(counts, [30, 90]);
    }
}
