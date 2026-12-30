//! Copy complete Annex B pictures from a DJI feed to an MP4 muxer.
//! Capture never waits for the disk, a pipe to the muxer, or an encoder.
mod mp4;
mod mux;
mod timing;
#[cfg(test)]
use crate::engine::Work;
use crate::engine::{Feed, Res, decoder, err, output};
use mux::Mux;
use std::{
    collections::VecDeque,
    path::PathBuf,
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering::*},
        mpsc::{self, Receiver, SyncSender},
    },
    time::{Duration, Instant},
};

const START: &[u8] = &[0, 0, 0, 1];
const MAX_FRAME: usize = 4 * 1024 * 1024;
const MAX_PENDING: usize = 8 * 1024 * 1024;
const WINDOW: Duration = Duration::from_secs(3);
const HISTORY: usize = 24 * 1024 * 1024;
const WAITING: u8 = 0;
const COPYING: u8 = 1;
const OVERFLOW: u8 = 2;
const REORDERED: u8 = 3;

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
    current: Option<Picture>,
    first_slice: Option<Instant>,
    history: VecDeque<Arc<Picture>>,
    bytes: usize,
    count: u64,
    declared: Option<f64>,
    reordered: bool,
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
    number: u64,
    rate: Option<f64>,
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
    sender: SyncSender<Arc<Picture>>,
}

impl Stream {
    // Drop old compressed data on every completed access unit. The byte and
    // picture limits also apply when a source emits a burst without pacing.
    fn trim(&mut self, now: Instant) {
        while self.history.front().is_some_and(|p| {
            now.saturating_duration_since(p.at) > WINDOW
                || self.bytes > HISTORY
                || self.history.len() > 720
        }) {
            self.bytes -= self.history.pop_front().unwrap().bytes.len();
        }
    }
    fn rates(&self) -> Option<(f64, u64)> {
        let first = self.history.front()?;
        let last = self.history.back()?;
        let span = last.at.saturating_duration_since(first.at).as_secs_f64();
        if span < 0.75 || self.history.len() < 8 {
            return None;
        }
        let fps = (self.history.len() - 1) as f64 / span;
        let rate = ((self.bytes - first.bytes.len()) as f64 * 8.0 / span).round() as u64;
        Some((fps, rate))
    }
    fn fps(&self) -> Option<f64> {
        self.declared.or_else(|| {
            let (measured, _) = self.rates()?;
            if !(5.0..=240.0).contains(&measured) {
                return None;
            }
            // Reject a misleading average from a decoder probe burst or a
            // long stall. Both halves must describe a similar frame rate.
            let mid = self.history.len() / 2;
            let left = self.history[mid]
                .at
                .saturating_duration_since(self.history.front()?.at)
                .as_secs_f64();
            if (left * measured / mid as f64 - 1.).abs() > 0.12 {
                return None;
            }
            let hz = [
                24., 25., 30., 48., 50., 60., 90., 100., 120., 144., 200., 240.,
            ]
            .into_iter()
            .find(|f: &f64| (*f - measured).abs() / measured < 0.015)
            .unwrap_or(measured);
            Some(hz)
        })
    }
    fn send(&mut self) {
        let Some(mut p) = self.current.take() else {
            return;
        };
        // Slice counts vary between transmitters. Do not retain doubled
        // growth capacity for the entire three-second history.
        if p.bytes.capacity() > p.bytes.len() + 4096 {
            p.bytes.shrink_to_fit();
        }
        let picture = Arc::new(p);
        let size = picture.bytes.len();
        self.bytes += size;
        self.history.push_back(picture.clone());
        self.trim(picture.at);
        if let Some(out) = &self.output {
            if out.session.queued.fetch_add(size, Relaxed) + size > MAX_PENDING
                || out.sender.try_send(picture).is_err()
            {
                out.session.queued.fetch_sub(size, Relaxed);
                self.fail();
            }
        }
    }
    fn fail(&mut self) {
        self.current = None;
        self.history.clear();
        self.bytes = 0;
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
                if &*self.headers.sps != n.as_slice() {
                    self.reordered = false;
                }
                self.declared = timing::fps(n);
                self.headers.sps = n.as_slice().into();
            } else {
                self.headers.pps = n.as_slice().into();
            }
            return;
        }

        if !matches!(kind, 1 | 5) || !self.headers.ready() {
            return;
        }
        if first {
            self.count += 1;
            // first_mb_in_slice=0 (1), followed by slice_type=1 (010)
            // or 6 (00111). Raw B slices need presentation timestamps
            // that a direct, decode-order copy cannot recover.
            if kind == 1 && (n[1] & 0xf0 == 0xa0 || n[1] & 0xfc == 0x9c) {
                self.reordered = true;
                if let Some(out) = self.output.take() {
                    out.session.status.store(REORDERED, Release);
                }
            }
            self.current = Some(Picture {
                at: self.first_slice.take().unwrap_or_else(Instant::now),
                number: self.count,
                rate: self.fps(),
                key: kind == 5,
                headers: self.headers.clone(),
                bytes: Vec::with_capacity(n.len() + START.len()),
            });
        }
        if let Some(picture) = &mut self.current {
            if picture.bytes.len() + START.len() + n.len() > MAX_FRAME {
                self.fail();
                return;
            }
            picture.bytes.extend_from_slice(START);
            picture.bytes.extend_from_slice(n);
        }
    }

    fn append(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            // Once the first slice bits are known, copy payloads in bulk.
            // Keep trailing zeroes pending across USB packet boundaries.
            if self.started && self.partial.len() >= 2 && self.zeros == 0 {
                let next = memchr::memmem::find(data, &[0, 0, 1]);
                let end = next.unwrap_or(data.len());
                let mut payload = end;
                while payload > 0 && data[payload - 1] == 0 {
                    payload -= 1;
                }
                if payload > MAX_FRAME - self.partial.len() {
                    self.fail();
                    self.partial.clear();
                    self.started = false;
                } else {
                    self.partial.extend_from_slice(&data[..payload]);
                }
                if next.is_none() {
                    self.zeros = (end - payload).min(MAX_FRAME);
                    return;
                }
                self.unit();
                self.partial.clear();
                self.started = true;
                data = &data[end + 3..];
                continue;
            }
            let b = data[0];
            data = &data[1..];
            if b == 1 && self.zeros >= 2 {
                self.unit();
                self.partial.clear();
                self.started = true;
                self.zeros = 0;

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
                        if boundary {
                            self.send();
                            if matches!(kind, 1 | 5) {
                                self.first_slice = Some(Instant::now());
                            }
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
            stream.append(bytes);
        }
    }
    #[cfg(any(test, feature = "ui-check"))]
    pub fn eof(&self) {
        // Only a finite fixture is known to end on a complete picture.
        if let Some(mut stream) = self.0.lock().unwrap().take() {
            stream.unit();
            stream.send();
        }
    }
    pub fn connected(&self) -> bool {
        self.0.lock().unwrap().is_some()
    }
    pub fn bitrate(&self) -> Option<u64> {
        let tap = self.0.lock().unwrap();
        let stream = tap.as_ref()?;
        if stream.history.back()?.at.elapsed() > Duration::from_secs(1) {
            return None;
        }
        Some(stream.rates()?.1)
    }
    pub fn fps(&self) -> Option<f64> {
        self.0.lock().unwrap().as_ref()?.fps()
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
        }
    }
}

#[cfg(test)]
pub(crate) fn record(feed: &Arc<Feed>, name: &str, minutes: u32) -> Option<Work> {
    prepare(feed, name, minutes, Instant::now()).map(Work::start)
}

pub(crate) fn prepare(
    feed: &Arc<Feed>,
    name: &str,
    minutes: u32,
    epoch: Instant,
) -> Option<impl FnOnce(Arc<AtomicBool>) -> Res<()> + Send + 'static + use<>> {
    // A decoder can read the entire probe window at startup. At low bitrates
    // this may contain hundreds of tiny frames, especially on Windows.
    // The byte budget above is still enforced independently per recording.
    let (sender, rx) = mpsc::sync_channel(512);
    let session = Arc::new(Session::default());
    let frame = feed.frame();
    let mut prefix = VecDeque::new();
    let mut offset = 0.;
    let mut measured = None;
    {
        let mut tap = feed.direct.0.lock().unwrap();
        let stream = tap.as_mut()?;
        if stream.output.is_some() || stream.reordered {
            return None;
        }
        stream.trim(epoch);
        if let Some(frame) = frame {
            let rate = stream.fps()?;
            measured = Some(rate);
            if epoch.saturating_duration_since(frame.at) > Duration::from_millis(500) {
                return None;
            }
            // Anchor to the displayed decoder timeline, not pipe write times:
            // a single write can include multiple future compressed pictures.
            let distance = epoch.saturating_duration_since(frame.at).as_secs_f64() * rate;
            let target = frame.number + distance.round() as u64;
            let pos = stream
                .history
                .iter()
                .rposition(|p| p.key && p.number <= target && p.headers == stream.headers)?;
            let key = &stream.history[pos];
            let skip = (target - key.number) as f64;
            if skip / rate > WINDOW.as_secs_f64() || target > stream.count + 2 {
                return None;
            }
            offset = -(skip / rate - 0.0005).max(0.);
            prefix.extend(stream.history.iter().skip(pos).cloned());
        } else if feed.count.load(Acquire) > 0 {
            // A previously active decoder with a stale frame has no valid clock anchor.
            return None;
        } else if let Some(pos) = stream
            .history
            .iter()
            .rposition(|p| p.key && p.headers == stream.headers)
        {
            prefix.extend(stream.history.iter().skip(pos).cloned());
        }
        stream.output = Some(Output {
            session: session.clone(),
            sender,
        });
    }
    let feed = feed.clone();
    let name = name.to_owned();
    let startup = Startup {
        epoch,
        prefix,
        offset,
        measured,
    };
    Some(move |stop: Arc<AtomicBool>| {
        // A filesystem can stall even when there is no helper process.
        // Detach the subscription on timeout and leave the blocked worker
        // owning only its private partial file, never the USB or UI thread.
        let state = session.clone();
        let progress = Arc::new(AtomicUsize::new(0));
        let heartbeat = progress.clone();
        let source = feed.clone();
        let (done, completion) = mpsc::channel();
        std::thread::spawn(move || {
            let result = run(&name, minutes, &state, rx, startup, || {
                heartbeat.fetch_add(1, Relaxed);
                if stop.load(Acquire) {
                    source.direct.detach(&state);
                }
            });
            let _ = done.send(result);
        });
        let result = wait_for_writer(&progress, completion, Duration::from_secs(5));
        feed.direct.detach(&session);
        result
    })
}

fn wait_for_writer(
    progress: &AtomicUsize,
    completion: Receiver<Res<()>>,
    timeout: Duration,
) -> Res<()> {
    loop {
        let start = progress.load(Relaxed);
        match completion.recv_timeout(timeout) {
            Ok(result) => return result,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("MP4 · Worker stopped".into()),
            Err(_) if start == progress.load(Relaxed) => {
                return Err("MP4 · Tiempo agotado / Timeout".into());
            }
            Err(_) => {}
        }
    }
}

struct Startup {
    epoch: Instant,
    prefix: VecDeque<Arc<Picture>>,
    offset: f64,
    measured: Option<f64>,
}

fn run(
    name: &str,
    minutes: u32,
    session: &Session,
    rx: Receiver<Arc<Picture>>,
    mut startup: Startup,
    mut poll: impl FnMut(),
) -> Res<()> {
    let mut clip: Option<Clip> = None;
    let limit = Duration::from_secs(u64::from(minutes) * 60);
    loop {
        poll();
        let picture = if let Some(p) = startup.prefix.pop_front() {
            p
        } else {
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(picture) => {
                    session.queued.fetch_sub(picture.bytes.len(), Relaxed);
                    picture
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                // An active decoder may already hold several seconds of
                // low-bitrate video. Silence on the pipe alone is therefore
                // not a muxer timeout. Mux guards its own blocked writes.
                Err(_) if clip.is_none() && startup.epoch.elapsed() > Duration::from_secs(1) => {
                    break;
                }
                Err(_) => continue,
            }
        };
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
                if startup.epoch.elapsed() > Duration::from_secs(1) {
                    break;
                }
                continue;
            }
            clip = Some(Clip::open(
                name,
                &picture,
                startup.offset,
                startup.measured.take(),
            )?);
            startup.offset = 0.;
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
        REORDERED => Err("H.264 · B-frames".into()),
        OVERFLOW => Err("H.264 · Cola llena / Buffer full".into()),
        _ => Err("H.264 · Sin fotograma clave / No keyframe".into()),
    }
}

enum Writer {
    Native(mp4::Mp4),
    External(Mux, crate::health::Child),
}
impl Writer {
    fn write(&mut self, data: &[u8]) -> Res<()> {
        match self {
            Self::Native(mp4) => mp4.write(data),
            Self::External(mux, _) => mux.write(data),
        }
    }
    fn finish(&mut self) -> Res<()> {
        match self {
            Self::Native(mp4) => mp4.finish(),
            Self::External(mux, _) => mux.finish(),
        }
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        if let Self::External(mux, _resource) = self {
            mux.close();
        }
    }
}

struct Clip {
    mux: Option<Writer>,
    tmp: PathBuf,
    path: PathBuf,
    start: Instant,
    headers: Headers,
}
impl Clip {
    fn open(name: &str, picture: &Picture, offset: f64, measured: Option<f64>) -> Res<Self> {
        let path = output(name, "mp4")?;
        let tmp = path.with_extension("partial");
        if path.try_exists().map_err(err)? || tmp.try_exists().map_err(err)? {
            return Err("MP4 · Archivo existente / File exists".into());
        }
        let rate = measured.or(picture.rate).ok_or("H.264 · FPS")?;
        if let Some(mp4) = mp4::Mp4::open(&tmp, &picture.headers, rate, offset)? {
            return Ok(Self {
                mux: Some(Writer::Native(mp4)),
                tmp,
                path,
                start: picture.at,
                headers: picture.headers.clone(),
            });
        }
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
                &format!("{rate:.6}"),
                "-f",
                "h264",
                "-i",
                "pipe:0",
                "-an",
                "-c:v",
                "copy",
                "-f",
                "mp4",
                "-use_editlist",
                "1",
                "-avoid_negative_ts",
                "disabled",
                "-output_ts_offset",
                &format!("{offset:.6}"),
                "-n",
            ])
            .arg(&tmp)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(err)?;
        let _resource = crate::health::child(mux.id());
        let mut clip = Self {
            mux: Some(Writer::External(Mux::new(mux), _resource)),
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
        self.mux.as_mut().unwrap().write(bytes)
    }
    fn finish(mut self) -> Res<()> {
        self.mux.take().unwrap().finish()?;
        std::fs::rename(&self.tmp, &self.path).map_err(err)
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        drop(self.mux.take());
        let _ = std::fs::remove_file(&self.tmp);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{self, Profile};

    #[test]
    fn history_expires_and_measures_without_timing_metadata() {
        let mut s = Stream::default();
        let base = Instant::now();
        for n in 0..=160u64 {
            let at = base + Duration::from_millis(n * 25);
            s.current = Some(Picture {
                at,
                number: n,
                key: n % 40 == 0,
                rate: None,
                headers: Headers::default(),
                bytes: vec![0; 1000],
            });
            s.send();
        }
        assert_eq!(s.history.front().unwrap().number, 40);
        assert_eq!(s.bytes, 121000);
        assert_eq!(s.rates(), Some((40., 320000)));
        assert_eq!(s.fps(), Some(40.));
        s.trim(base + Duration::from_secs(8));
        assert!(s.history.is_empty() && s.bytes == 0 && s.fps().is_none());
    }

    #[test]
    fn burst_does_not_invent_a_rate() {
        let mut stream = Stream::default();
        stream.append(&[0, 0, 1, 7, 3, 0, 0, 1, 8, 7]);
        for _ in 0..200 {
            stream.append(&[0, 0, 1, 5, 128]);
        }
        assert!(stream.fps().is_none());
    }

    #[test]
    #[ignore = "requires a bundled decoder and a 30 fps sequence with an IDR every second"]
    fn aligned_preroll() {
        let dir = std::env::var("FPV_FIXTURES").unwrap();
        let f = Arc::new(Feed::default());
        let playback = engine::connect(
            format!("demo:{dir}/channel-1.h264"),
            f.clone(),
            Profile::default(),
        );
        let start = Instant::now();
        while f.count.load(Acquire) < 46 {
            assert!(start.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(1));
        }
        let epoch = Instant::now();
        let n = f.count.load(Acquire);
        assert!((46..=50).contains(&n));
        let capture = Work::start(prepare(&f, "Preroll", 0, epoch).unwrap());
        println!("Starting preview at frame {n}");
        playback.join().unwrap();
        capture.join().unwrap();
        let path = std::fs::read_dir(crate::engine::directory())
            .unwrap()
            .filter_map(Result::ok)
            .map(|p| p.path())
            .find(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("Preroll-")
            })
            .unwrap();
        assert_eq!(crate::benchmark::samples(&path).unwrap(), 120);
    }

    fn subscribe() -> (Stream, Receiver<Arc<Picture>>, Arc<Session>) {
        let session = Arc::new(Session::default());
        let (sender, rx) = mpsc::sync_channel(2);
        let stream = Stream {
            output: Some(Output {
                session: session.clone(),
                sender,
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
    fn b_slices_require_reencoding_for_this_input_only() {
        for slice in [0xa1, 0x9d] {
            let f = Arc::new(Feed::default());
            f.direct.connect();
            f.direct.push(&[
                0, 0, 1, 7, 3, 0, 0, 1, 8, 7, 0, 0, 1, 5, 128, 0, 0, 1, 1, slice, 0, 0, 1,
            ]);
            assert!(prepare(&f, "Reordered", 0, Instant::now()).is_none());
            f.direct.disconnect();
            f.direct.connect();
            assert!(prepare(&f, "New", 0, Instant::now()).is_some());
        }
    }

    #[test]
    fn disk_stall_times_out() {
        let (_tx, rx) = mpsc::channel();
        assert!(wait_for_writer(&AtomicUsize::new(0), rx, Duration::from_millis(1)).is_err());
    }

    #[test]
    fn bulk_matches_single_byte_for_every_packet_split() {
        let data = [
            0, 0, 1, 7, 3, 0, 0, 0, 1, 8, 7, 0, 0, 1, 5, 128, 3, 0, 0, 3, 1, 2, 0, 0, 0, 0, 1, 5,
            32, 1, 0, 0, 1, 1, 128, 4, 0, 0, 3, 1, 0, 0, 1, 1, 128, 5, 0, 0, 1,
        ];
        for size in 1..=data.len() {
            let (mut stream, rx, _) = subscribe();
            for chunk in data.chunks(size) {
                stream.append(chunk);
            }
            assert_eq!(
                rx.try_recv().unwrap().bytes,
                [0, 0, 0, 1, 5, 128, 3, 0, 0, 3, 1, 2, 0, 0, 0, 1, 5, 32, 1]
            );
            assert_eq!(
                rx.try_recv().unwrap().bytes,
                [0, 0, 0, 1, 1, 128, 4, 0, 0, 3, 1]
            );
            assert!(rx.try_recv().is_err());
        }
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
        // Continuous buffering also finishes the preceding non-IDR slice.
        assert!(!rx.try_recv().unwrap().key);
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
            }),
            ..Default::default()
        };
        stream.append(&bytes);
        stream.unit();
        stream.send();
        drop(stream);
        let (tx2, rx2) = mpsc::sync_channel(180);
        let mut count = 0;
        for (i, p) in rx.into_iter().enumerate() {
            count += 1;
            if i < 7 {
                state.queued.fetch_sub(p.bytes.len(), Relaxed);
                continue;
            }
            let mut p = Arc::try_unwrap(p).ok().unwrap();
            if i >= 38 {
                p.at += Duration::from_secs(60);
            }
            tx2.send(Arc::new(p)).unwrap();
        }
        drop(tx2);
        assert_eq!(count, 150);
        run(
            "Split",
            1,
            &state,
            rx2,
            Startup {
                epoch: Instant::now(),
                prefix: VecDeque::new(),
                offset: 0.,
                measured: None,
            },
            || {},
        )
        .unwrap();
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
