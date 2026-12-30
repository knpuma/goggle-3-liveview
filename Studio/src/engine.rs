//! One producer per input. The preview and recorders share immutable frames.
//! No consumer can build an unbounded queue or block a USB read.
use crate::{direct, input, media, replay::Replay};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::*},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
pub type Res<T> = Result<T, String>;
pub const SIZE: usize = 1920 * 1080 * 4;
pub fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}
pub fn directory() -> PathBuf {
    #[cfg(any(test, feature = "ui-check"))]
    if let Some(dir) = std::env::var_os("FPV_TEST_DIR") {
        return dir.into();
    }
    home()
        .join(if cfg!(windows) { "Videos" } else { "Movies" })
        .join("Goggle 3 LiveView")
}
pub fn output(prefix: &str, ext: &str) -> Res<PathBuf> {
    let dir = directory();
    std::fs::create_dir_all(&dir).map_err(err)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(err)?
        .as_micros();
    Ok(dir.join(format!("{prefix}-{timestamp}.{ext}")))
}
pub fn err(e: impl ToString) -> String {
    e.to_string()
}
pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}
pub fn decoder() -> Res<Command> {
    let exe = std::env::current_exe().map_err(err)?;
    let path = exe.with_file_name(if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    });
    #[cfg(any(test, feature = "ui-check"))]
    let path = if path.exists() {
        path
    } else {
        let asset = if cfg!(all(windows, target_arch = "aarch64")) {
            "../Windows/third_party/ffmpeg-arm64/ffmpeg.exe"
        } else if cfg!(windows) {
            "../Windows/third_party/ffmpeg-x64/ffmpeg.exe"
        } else if cfg!(target_arch = "x86_64") {
            "../third_party/ffmpeg/ffmpeg-intel"
        } else {
            "../third_party/ffmpeg/ffmpeg"
        };
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(asset)
    };
    let mut c = Command::new(path);
    quiet(&mut c).args(["-hide_banner", "-loglevel", "error"]);
    Ok(c)
}
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub hardware: bool,
    pub low: bool,
    pub replay: bool,
    // Older preferences always serialized direct=false, even for an
    // untouched default. A distinct key retains explicit 0.8.4 choices.
    #[serde(rename = "automatic")]
    pub direct: bool,
    pub auto: bool,
    pub hevc: bool,
    pub quality: usize,
    pub minutes: u32,
}
impl Default for Profile {
    fn default() -> Self {
        Self {
            hardware: true,
            low: false,
            replay: false,
            direct: true,
            auto: false,
            hevc: false,
            quality: 1,
            minutes: 0,
        }
    }
}
impl Profile {
    pub fn bitrate(self) -> u32 {
        (if self.hevc { 4 } else { 6 }) * 1_000_000 << self.quality.min(2)
    }
}
// One spare buffer per feed, returned by the last reader even if a recorder
// outlives the display. Weak references prevent retention after disconnect.
type Spare = Mutex<Option<Vec<u8>>>;
pub struct Frame {
    pub(crate) spare: std::sync::Weak<Spare>,
    pub pixels: Vec<u8>,
    pub number: u64,
    pub at: Instant,
}
impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(spare) = self.spare.upgrade() {
            if let Ok(mut slot) = spare.try_lock() {
                if slot.is_none() {
                    *slot = Some(std::mem::take(&mut self.pixels));
                }
            }
        }
    }
}
// Keep at most one unread predecessor. An on-time viewer holds no extra
// pixels. A stalled viewer always returns to live video within one refresh.
#[derive(Default)]
struct Preview {
    latest: Option<Arc<Frame>>,
    pending: Option<Arc<Frame>>,
    shown: u64,
}
impl Preview {
    fn publish(&mut self, frame: Arc<Frame>) -> bool {
        let now = frame.at;
        let old = self.latest.replace(frame);
        let cut = old
            .as_ref()
            .is_some_and(|f| now.saturating_duration_since(f.at) > Duration::from_millis(500));
        self.pending = old.filter(|f| {
            f.number > self.shown && now.saturating_duration_since(f.at) < Duration::from_millis(50)
        });
        cut
    }
    fn take(&mut self, now: Instant, low: bool) -> Option<(Arc<Frame>, bool)> {
        let pending = self
            .pending
            .take()
            .filter(|f| !low && now.saturating_duration_since(f.at) < Duration::from_millis(50));
        let more = pending.is_some();
        let frame = pending.or_else(|| self.latest.clone())?;
        if now.saturating_duration_since(frame.at) >= Duration::from_secs(2) {
            return None;
        }
        self.shown = frame.number;
        Some((frame, more))
    }
}
#[derive(Default)]
pub struct Feed {
    spare: Arc<Spare>,
    writer: Mutex<Option<std::sync::mpsc::SyncSender<Arc<Frame>>>>,
    preview: Mutex<Preview>,
    arrived: std::sync::Condvar,
    wake: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>>,
    pub count: AtomicU64,
    pub cuts: AtomicU64,
    pub replay: Mutex<Replay>,
    pub(crate) direct: direct::Tap,
    method: AtomicU8,
    rate: OutputRate,
}
type OutputRate = Mutex<Option<Arc<crate::health::FileRate>>>;
static MOSAIC_RATE: OutputRate = Mutex::new(None);
const H264: u8 = 1;
const H265: u8 = 2;
const FALLBACK: u8 = 3;

pub fn mosaic_bitrate() -> Option<u64> {
    MOSAIC_RATE.lock().unwrap().as_ref()?.bits()
}
impl Feed {
    pub fn record_method(&self) -> Option<&'static str> {
        match self.method.load(Acquire) {
            H264 => Some("h264"),
            H265 => Some("hevc"),
            FALLBACK => Some("fallback"),
            _ => self
                .direct
                .status()
                .map(|ready| if ready { "copy" } else { "wait" }),
        }
    }
    pub fn bitrate(&self) -> Option<u64> {
        self.direct.bitrate()
    }
    pub fn source_fps(&self) -> Option<f64> {
        self.direct.fps()
    }
    pub fn encoded_bitrate(&self) -> Option<u64> {
        self.rate.lock().unwrap().as_ref()?.bits()
    }
    #[cfg(test)]
    pub fn direct_status(&self) -> Option<bool> {
        self.direct.status()
    }
    pub fn frame(&self) -> Option<Arc<Frame>> {
        self.preview
            .lock()
            .unwrap()
            .latest
            .clone()
            .filter(|f| f.at.elapsed() < Duration::from_secs(2))
    }
    // Only the mosaic sampler waits. The UI, USB producer and individual
    // writers stay independent. All four inputs share the same deadline.
    fn next_for_grid(&self, number: u64, until: Instant) -> Option<Arc<Frame>> {
        let guard = self.preview.lock().unwrap();
        let (current, _) = self
            .arrived
            .wait_timeout_while(
                guard,
                until.saturating_duration_since(Instant::now()),
                |p| p.latest.as_ref().is_some_and(|f| f.number == number),
            )
            .unwrap();
        current.latest.clone()
    }
    pub fn on_video(&self, wake: impl Fn() + Send + Sync + 'static) {
        let _ = self.wake.set(Box::new(wake));
    }
    pub fn preview(&self, low: bool) -> Option<(Arc<Frame>, bool)> {
        self.preview.lock().unwrap().take(Instant::now(), low)
    }
    fn publish(&self, pixels: Vec<u8>) -> Option<Vec<u8>> {
        if pixels.len() != SIZE && pixels.len() != media::nv12::SIZE {
            return None;
        }
        let at = Instant::now();
        let number = self.count.fetch_add(1, Relaxed) + 1;
        let frame = Arc::new(Frame {
            pixels,
            number,
            at,
            spare: Arc::downgrade(&self.spare),
        });
        if let Some(tx) = self.writer.lock().unwrap().as_ref() {
            let _ = tx.try_send(frame.clone());
        }
        let cut = self.preview.lock().unwrap().publish(frame);
        self.arrived.notify_one();
        if cut {
            self.cuts.fetch_add(1, Relaxed);
        }
        // Never hold the feed mutex while notifying the event loop.
        if let Some(wake) = self.wake.get() {
            wake()
        }
        self.spare.lock().unwrap().take()
    }
    pub fn clear(&self) {
        self.direct.disconnect();
        *self.preview.lock().unwrap() = Preview::default();
        self.spare.lock().unwrap().take();
        *self.replay.lock().unwrap() = Replay::default();
    }
}
pub struct Work {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<Res<()>>>,
}
impl Work {
    pub fn start(f: impl FnOnce(Arc<AtomicBool>) -> Res<()> + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        Self {
            stop,
            handle: Some(thread::spawn(move || f(flag))),
        }
    }
    pub fn stop(&self) {
        self.stop.store(true, Release)
    }
    pub fn finished(&self) -> bool {
        self.handle.as_ref().is_none_or(|h| h.is_finished())
    }
    pub fn join(mut self) -> Res<()> {
        self.handle
            .take()
            .unwrap()
            .join()
            .map_err(|_| "Worker stopped".to_string())?
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        self.stop()
    }
}
struct Link {
    pipe: std::process::ChildStdin,
    replay: Option<Arc<Feed>>,
    direct: Option<Arc<Feed>>,
}
impl Write for Link {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let n = self.pipe.write(b)?;
        if let Some(source) = &self.direct {
            source.direct.push(&b[..n]);
        }
        if let Some(source) = &self.replay {
            source.replay.lock().unwrap().append(&b[..n])
        }
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.pipe.flush()
    }
}
#[cfg(windows)]
static D3D_DECODE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

#[cfg(windows)]
pub fn decoder_acceleration() -> Option<bool> {
    D3D_DECODE.get().copied()
}

// Run the installed decoder, not just an adapter query. Some Windows drivers
// advertise D3D11 but fail to deliver a decoded NV12 frame. Test a single
// locally generated High Profile IDR once before any live USB data is read.
#[cfg(windows)]
fn probe_d3d11() -> bool {
    if !media::display_adapter() {
        return false;
    }
    let Ok(mut cmd) = decoder() else { return false };
    let Ok(mut proc) = cmd
        .args([
            "-abort_on",
            "empty_output",
            "-filter_threads",
            "1",
            "-hwaccel",
            "d3d11va",
            "-colorspace",
            "bt709",
            "-flags2",
            "+showall",
            "-threads",
            "2",
            "-f",
            "h264",
            "-i",
            "pipe:0",
            "-an",
            "-pix_fmt",
            "nv12",
            "-vf",
            "scale=1920:1080:out_color_matrix=bt709:out_range=tv",
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    let sent = proc
        .stdin
        .take()
        .is_some_and(|mut pipe| pipe.write_all(include_bytes!("media/probe.h264")).is_ok());
    let start = Instant::now();
    while sent && start.elapsed() < Duration::from_secs(3) {
        match proc.try_wait() {
            Ok(Some(exit)) => return exit.success(),
            Ok(None) => thread::sleep(Duration::from_millis(12)),
            Err(_) => break,
        }
    }
    let _ = proc.kill();
    let _ = proc.wait();
    false
}

pub fn connect(id: String, f: Arc<Feed>, p: Profile) -> Work {
    f.clear();
    f.count.store(0, Relaxed);
    f.cuts.store(0, Relaxed);
    let compressed = id.starts_with("dji:")
        || (cfg!(any(test, feature = "ui-check")) && id.starts_with("demo:"));
    if compressed {
        f.direct.connect();
    }
    Work::start(move |stop| {
        if id.starts_with("uvc:") {
            return media::capture(&id, move |buf| f.publish(buf), stop);
        }
        let mut c = decoder()?;
        #[cfg(windows)]
        let accel = if p.hardware && *D3D_DECODE.get_or_init(probe_d3d11) {
            "d3d11va"
        } else {
            "none"
        };
        #[cfg(not(windows))]
        let accel = if p.hardware { "auto" } else { "none" };
        if stop.load(Acquire) {
            return Ok(());
        }
        c.args([
            "-filter_threads",
            "1",
            "-hwaccel",
            accel,
            // Default untagged HD sources to BT.709 before the scale filter.
            "-colorspace",
            "bt709",
            "-flags2",
            "+showall",
            "-threads",
            "2",
            "-probesize",
            "65536",
            "-analyzeduration",
            "0",
        ]);
        if p.low {
            c.args(["-thread_type", "slice"]);
        }
        #[cfg(any(test, feature = "ui-check"))]
        if id.starts_with("demo:") {
            c.args(["-re", "-readrate_initial_burst", "0.001", "-r", "30"]);
        }
        let mut proc = c
            .args([
                "-f",
                "h264",
                "-i",
                "pipe:0",
                "-an",
                "-pix_fmt",
                "nv12",
                "-vf",
                "scale=1920:1080:out_color_matrix=bt709:out_range=tv",
                "-fps_mode",
                "passthrough",
                "-threads",
                "1",
                "-f",
                "rawvideo",
                // Limit raw packets held while a display or encoder is busy.
                "-thread_queue_size",
                "2",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(err)?;
        let _resource = crate::health::child(proc.id());
        let link = Link {
            pipe: proc.stdin.take().unwrap(),
            replay: (p.replay && id.starts_with("dji:")).then(|| f.clone()),
            direct: compressed.then(|| f.clone()),
        };
        let mut out = proc.stdout.take().unwrap();
        let flag = stop.clone();
        let writer = thread::spawn(move || {
            #[cfg(any(test, feature = "ui-check"))]
            if let Some(path) = id.strip_prefix("demo:") {
                let mut link = link;
                std::io::copy(&mut std::fs::File::open(path).map_err(err)?, &mut link)
                    .map_err(err)?;
                if let Some(source) = &link.direct {
                    source.direct.eof();
                }
                return Ok(());
            }
            input::stream(&id, link, flag)
        });
        let flag = stop.clone();
        let reader = thread::spawn(move || {
            let mut pixels = vec![0; media::nv12::SIZE];
            while !flag.load(Acquire) && out.read_exact(&mut pixels).is_ok() {
                pixels = f
                    .publish(pixels)
                    .filter(|v| v.len() == media::nv12::SIZE)
                    .unwrap_or_else(|| vec![0; media::nv12::SIZE]);
            }
        });
        while !stop.load(Acquire) && !reader.is_finished() {
            thread::sleep(Duration::from_millis(25))
        }
        let requested = stop.swap(true, AcqRel);
        if requested {
            let _ = proc.kill();
        }
        let rc = proc.wait().map_err(err)?;
        reader.join().map_err(|_| "Video read failed")?;
        let source = writer.join().map_err(|_| "Input failed")?;
        if requested {
            return Ok(());
        }
        source?;
        if !rc.success() {
            return Err(format!("H.264 · {rc}"));
        }
        Ok(())
    })
}
type GridFrames = [Option<Arc<Frame>>; 4];

/// Sample on a separate clock so starting a hardware encoder, writing an MP4
/// or rolling a segment cannot delay the next sample. Queue references only.
struct Sampler {
    rx: std::sync::mpsc::Receiver<(Instant, GridFrames)>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}
impl Sampler {
    fn new(feeds: Vec<Arc<Feed>>, stop: Arc<AtomicBool>, epoch: Instant) -> Self {
        // Starting five encoders together can occupy the writer for more
        // than 100 ms. Reserve 200 ms of references, never pixel copies.
        let (tx, rx) = std::sync::mpsc::sync_channel(6);
        let done = stop.clone();
        let worker = thread::spawn(move || {
            let interval = Duration::from_secs_f64(1.0 / 30.);
            let mut tick = epoch;
            let mut previous = [0; 4];
            while !done.load(Acquire) {
                thread::sleep(tick.saturating_duration_since(Instant::now()));
                if done.load(Acquire) {
                    break;
                }
                let at = crate::cadence::deadline(tick, Instant::now(), interval);
                tick = at + interval;
                let mut frames: GridFrames =
                    std::array::from_fn(|i| feeds.get(i).and_then(|f| f.frame()));
                // A 30 Hz source and the sampler can straddle the same tick
                // repeatedly. Pin fresh slots first, then allow a late source
                // up to 2/3 of a period before reusing its last picture.
                let until = at + interval * 2 / 3;
                for (i, slot) in frames.iter_mut().enumerate() {
                    if slot.as_ref().is_some_and(|f| {
                        f.number == previous[i] && f.at.elapsed() < Duration::from_millis(50)
                    }) {
                        *slot = feeds[i].next_for_grid(previous[i], until);
                    }
                    previous[i] = slot.as_ref().map_or(0, |f| f.number);
                }
                if frames
                    .iter()
                    .flatten()
                    .any(|f| f.at.elapsed() <= Duration::from_millis(65))
                {
                    // A saturated encoder must not stall capture or accumulate
                    // unbounded latency. The original slot time preserves gaps.
                    if let Err(std::sync::mpsc::TrySendError::Disconnected(_)) =
                        tx.try_send((at, frames))
                    {
                        break;
                    }
                }
            }
        });
        Self {
            rx,
            stop,
            worker: Some(worker),
        }
    }
}
impl Drop for Sampler {
    fn drop(&mut self) {
        self.stop.store(true, Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

// Preserve the ten-frame burst allowance. The queue holds only references,
// and ten decoded NV12 frames occupy less than four BGRA frames.
const RECORD_DEPTH: usize = 10;
#[cfg(test)]
pub fn record(feeds: Vec<Arc<Feed>>, p: Profile, name: String, skipped: Arc<AtomicU64>) -> Work {
    record_at(feeds, p, name, skipped, Instant::now())
}

// Install the subscriber before returning from REC, even when the OS has
// not yet scheduled the writer. Fallback never runs both encoders in parallel.
fn subscribe(feed: &Feed, method: u8) -> std::sync::mpsc::Receiver<Arc<Frame>> {
    let (sender, receiver) = std::sync::mpsc::sync_channel(RECORD_DEPTH);
    *feed.writer.lock().unwrap() = Some(sender);
    feed.method.store(method, Release);
    receiver
}
pub fn record_at(
    feeds: Vec<Arc<Feed>>,
    p: Profile,
    name: String,
    skipped: Arc<AtomicU64>,
    epoch: Instant,
) -> Work {
    let individual = feeds.len() == 1;
    let candidate = individual && p.direct && !p.hevc && feeds[0].direct.connected();
    let copy = if candidate {
        direct::prepare(&feeds[0], &name, p.minutes, epoch)
    } else {
        None
    };
    let mut single = (individual && copy.is_none()).then(|| {
        subscribe(
            &feeds[0],
            if candidate {
                FALLBACK
            } else if p.hevc {
                H265
            } else {
                H264
            },
        )
    });
    Work::start(move |stop| {
        let mut epoch = epoch;
        let mut name = name;
        if let Some(run) = copy {
            let failure = match run(stop.clone()) {
                Ok(()) => return Ok(()),
                Err(e) if stop.load(Acquire) || !feeds[0].direct.connected() => return Err(e),
                Err(e) => e,
            };
            // A finalized direct segment is never overwritten. The replacement
            // file starts on the live timeline at handover, not at the old REC.
            epoch = Instant::now();
            name.push_str("-H264");
            single = Some(subscribe(&feeds[0], FALLBACK));
            if stop.load(Acquire) {
                feeds[0].writer.lock().unwrap().take();
                feeds[0].method.store(0, Release);
                return Err(failure);
            }
        }
        let rate = if individual {
            &feeds[0].rate
        } else {
            &MOSAIC_RATE
        };
        struct Subscription<'a>(&'a OutputRate, Option<&'a Feed>);
        impl Drop for Subscription<'_> {
            fn drop(&mut self) {
                self.0.lock().unwrap().take();
                if let Some(f) = self.1 {
                    f.writer.lock().unwrap().take();
                    f.method.store(0, Release);
                }
            }
        }
        let _subscription = Subscription(rate, individual.then(|| feeds[0].as_ref()));
        let mut encoder: Option<media::Recorder> = None;
        let mut last = [0u64; 4];
        let mut start = epoch;
        let grid = single
            .is_none()
            .then(|| Sampler::new(feeds.clone(), stop.clone(), epoch));
        let mut clock = crate::cadence::Clock::default();
        let mut draining = false;
        loop {
            let (scheduled, frames) = if let Some(rx) = &single {
                if !draining && stop.load(Acquire) {
                    feeds[0].writer.lock().unwrap().take();
                    draining = true;
                }
                let next = match rx.recv_timeout(Duration::from_millis(40)) {
                    Ok(frame) => frame,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => break,
                };
                (next.at, [Some(next), None, None, None])
            } else {
                // Both paths drain their bounded queue on stop, preserving
                // the same timestamp and split handling for the last frames.
                match grid.as_ref().unwrap().rx.recv() {
                    Ok(sample) => sample,
                    Err(_) if stop.load(Acquire) => break,
                    Err(_) => return Err("Mosaic sampler stopped".into()),
                }
            };
            let Some(at) = frames.iter().flatten().map(|f| f.at).max() else {
                continue;
            };
            let numbers = std::array::from_fn(|i| {
                frames
                    .get(i)
                    .and_then(|f| f.as_ref())
                    .map_or(0, |f| f.number)
            });
            if single.is_some() && numbers == last {
                continue;
            }
            for (prev, n) in last.into_iter().zip(numbers) {
                if prev > 0 {
                    skipped.fetch_add(n.saturating_sub(prev + 1), Relaxed);
                }
            }
            last = numbers;
            if p.minutes > 0
                && scheduled.saturating_duration_since(start).as_secs() >= u64::from(p.minutes) * 60
            {
                if let Some(enc) = encoder.take() {
                    enc.finish()?;
                }
                start = scheduled;
            }
            if encoder.is_none() {
                let path = output(&name, "mp4")?;
                encoder = Some(media::Recorder::new(
                    &path,
                    p.hevc,
                    p.bitrate(),
                    30,
                    single.is_some() && frames[0].as_ref().is_some_and(|f| f.pixels.len() == SIZE),
                )?);
                clock = crate::cadence::Clock::default();
                *rate.lock().unwrap() = Some(crate::health::FileRate::track(path));
            }
            let enc = encoder.as_mut().unwrap();
            let result = if single.is_some() {
                enc.push(
                    &frames[0].as_ref().unwrap().pixels,
                    clock.pts(numbers[0], at.saturating_duration_since(start)),
                )
            } else {
                enc.push_grid(
                    &frames,
                    scheduled.saturating_duration_since(start).as_millis() as u64,
                )
            };
            if let Err(e) = result {
                let _ = encoder.take().unwrap().finish();
                return Err(e);
            }
        }
        if let Some(enc) = encoder {
            enc.finish()?
        }
        Ok(())
    })
}
pub fn snapshot(frame: Arc<Frame>, slot: usize) -> Res<()> {
    let mut rgba = Vec::with_capacity(SIZE);
    if frame.pixels.len() == media::nv12::SIZE {
        media::nv12::visit::<1>(&frame.pixels, |[r, g, b]| rgba.extend([r, g, b, 255]));
    } else {
        for p in frame.pixels.chunks_exact(4) {
            rgba.extend([p[2], p[1], p[0], 255]);
        }
    }
    image::save_buffer(
        output(&format!("Pilot-{slot}"), "png")?,
        &rgba,
        1920,
        1080,
        image::ExtendedColorType::Rgba8,
    )
    .map_err(err)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn auto_selects_per_source_without_changing_manual_modes() {
        let f = Arc::new(Feed::default());
        let auto = Profile::default();
        assert!(auto.direct && !auto.hevc);
        let check = |p, method| {
            let job = record(vec![f.clone()], p, "Method".into(), Default::default());
            assert_eq!(f.record_method(), Some(method));
            job.stop();
            job.join().unwrap();
            assert!(f.record_method().is_none());
        };
        check(auto, "h264");
        f.direct.connect();
        f.publish(vec![128; media::nv12::SIZE]);
        // A decoded frame exists, but no usable compressed keyframe.
        check(auto, "fallback");
        check(
            Profile {
                direct: false,
                ..auto
            },
            "h264",
        );
        check(Profile { hevc: true, ..auto }, "hevc");
    }

    #[test]
    #[ignore = "requires native H.264 encoder and FPV_TEST_DIR"]
    fn automatic_handover_keeps_recording_after_copy_failure() {
        let _dir = std::env::var("FPV_TEST_DIR").unwrap();
        let f = Arc::new(Feed::default());
        f.direct.connect();
        let job = record(
            vec![f.clone()],
            Profile::default(),
            "Recovery".into(),
            Default::default(),
        );
        assert_eq!(f.record_method(), Some("wait"));
        // Force a malformed, overlong access unit, then continue delivering
        // healthy decoder output. The live encoder must take over on its own.
        f.direct.push(&[0, 0, 1, 5, 128]);
        f.direct.push(&vec![128; 4 * 1024 * 1024 + 128]);
        let start = Instant::now();
        while f.record_method() != Some("fallback") {
            assert!(!job.finished() && start.elapsed() < Duration::from_secs(3));
            thread::sleep(Duration::from_millis(5));
        }
        let mut pixels = vec![128; media::nv12::SIZE];
        for i in 0..30 {
            pixels[0] = i;
            pixels = f
                .publish(pixels)
                .unwrap_or_else(|| vec![128; media::nv12::SIZE]);
            thread::sleep(Duration::from_millis(33));
        }
        job.stop();
        job.join().unwrap();
        assert!(f.record_method().is_none());
        let files = std::fs::read_dir(directory())
            .unwrap()
            .flatten()
            .filter(|f| {
                f.file_name()
                    .to_string_lossy()
                    .starts_with("Recovery-H264-")
            })
            .collect::<Vec<_>>();
        assert_eq!(files.len(), 1);
        assert_eq!(crate::benchmark::samples(&files[0].path()).unwrap(), 30);
    }

    #[test]
    fn preview_recovers_one_unread_frame_without_queuing_stale_video() {
        let start = Instant::now();
        let frame = |n: u64| {
            Arc::new(Frame {
                pixels: Vec::new(),
                number: n,
                at: start + Duration::from_millis(n * 33),
                spare: Default::default(),
            })
        };
        let mut p = Preview::default();
        p.publish(frame(1));
        p.publish(frame(2));
        let (one, again) = p.take(frame(2).at, false).unwrap();
        assert_eq!(one.number, 1);
        assert!(again);
        let (two, again) = p.take(frame(2).at, false).unwrap();
        assert_eq!(two.number, 2);
        assert!(!again);
        p.publish(frame(3));
        p.publish(frame(4));
        assert_eq!(p.take(frame(4).at, true).unwrap().0.number, 4);
        for n in 5..=70 {
            p.publish(frame(n));
        }
        let (live, again) = p
            .take(frame(70).at + Duration::from_millis(20), false)
            .unwrap();
        assert_eq!(live.number, 70);
        assert!(!again);
        assert!(
            p.take(frame(70).at + Duration::from_secs(2), false)
                .is_none()
        );
    }
    #[test]
    fn sampler_wakes_on_new_frame_and_keeps_stalled_slot_at_deadline() {
        let feed = Arc::new(Feed::default());
        feed.publish(vec![0; media::nv12::SIZE]);
        let second = feed.clone();
        let producer = thread::spawn(move || {
            thread::sleep(Duration::from_millis(3));
            second.publish(vec![1; media::nv12::SIZE]);
        });
        let until = Instant::now() + Duration::from_secs(2);
        assert_eq!(feed.next_for_grid(1, until).unwrap().number, 2);
        producer.join().unwrap();
        assert_eq!(feed.next_for_grid(2, Instant::now()).unwrap().number, 2);
        assert_eq!(feed.preview(true).unwrap().0.number, 2);
    }
    #[test]
    fn wake_after_publish_does_not_lock_the_feed() {
        let f = Arc::new(Feed::default());
        let weak = Arc::downgrade(&f);
        f.on_video(move || assert!(weak.upgrade().unwrap().frame().is_some()));
        f.publish(vec![0; media::nv12::SIZE]);
        f.clear();
        assert!(f.preview(false).is_none());
    }
    #[test]
    fn limits() {
        let f = Feed::default();
        for n in 1..=4 {
            f.publish(vec![n; SIZE]);
        }
        assert_eq!(f.frame().unwrap().pixels[0], 4);
        f.clear();
        assert!(f.frame().is_none());
        assert!(f.spare.lock().unwrap().is_none());
    }
    #[test]
    fn burst_while_encoder_is_busy() {
        let f = Feed::default();
        let (tx, rx) = std::sync::mpsc::sync_channel(RECORD_DEPTH);
        *f.writer.lock().unwrap() = Some(tx);
        for i in 1..=11 {
            f.publish(vec![i; media::nv12::SIZE]);
        }
        assert_eq!(f.frame().unwrap().number, 11);
        let queued: Vec<_> = rx.try_iter().map(|frame| frame.pixels[0]).collect();
        assert_eq!(queued, (1..=10).collect::<Vec<_>>());
        f.publish(vec![12; media::nv12::SIZE]);
        assert_eq!(rx.try_recv().unwrap().number, 12);
    }
    #[test]
    fn recycle_after_last_consumer() {
        let f = Feed::default();
        let data = vec![7; media::nv12::SIZE];
        let ptr = data.as_ptr();
        f.publish(data);
        let held = f.preview(false).unwrap().0;
        assert!(f.publish(vec![8; media::nv12::SIZE]).is_none());
        assert_eq!(held.pixels[0], 7);
        drop(held);
        let returned = f.publish(vec![9; media::nv12::SIZE]).unwrap();
        assert_eq!(returned.as_ptr(), ptr);
        assert_eq!(f.frame().unwrap().pixels[0], 9);
        assert!(f.publish(vec![0; 7]).is_none());
        assert_eq!(f.count.load(Relaxed), 3);
    }
    #[test]
    #[ignore = "requires five native H.264 encoders and an empty FPV_TEST_DIR"]
    fn preview_and_recording_together() {
        let root = PathBuf::from(std::env::var_os("FPV_TEST_DIR").unwrap());
        let feeds: Vec<_> = (0..4).map(|_| Arc::new(Feed::default())).collect();
        let jobs: Vec<_> = (0..5)
            .map(|i| {
                record(
                    if i == 4 {
                        feeds.clone()
                    } else {
                        vec![feeds[i].clone()]
                    },
                    Profile::default(),
                    format!("Cadence-{i}"),
                    Default::default(),
                )
            })
            .collect();
        let mut reusable: [Option<Vec<u8>>; 4] = Default::default();
        let mut previews = [0; 4];
        let start = Instant::now();
        for n in 0..90 {
            let time = start + Duration::from_secs_f64(n as f64 / 30.);
            thread::sleep(time.saturating_duration_since(Instant::now()));
            for (i, f) in feeds.iter().enumerate() {
                let mut data = reusable[i]
                    .take()
                    .unwrap_or_else(|| vec![128; media::nv12::SIZE]);
                data[..1920 * 1080].fill(16 + ((n + i * 25) % 210) as u8);
                reusable[i] = f.publish(data);
                let (frame, more) = f.preview(false).unwrap();
                assert!(!more);
                assert_eq!(frame.number, previews[i] + 1);
                previews[i] = frame.number;
            }
        }
        for job in &jobs {
            job.stop();
        }
        for job in jobs {
            job.join().unwrap();
        }
        assert_eq!(previews, [90; 4]);
        let mut files = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .filter(|f| f.file_name().to_string_lossy().starts_with("Cadence-"))
            .map(|f| f.path())
            .collect::<Vec<_>>();
        files.sort();
        assert_eq!(files.len(), 5);
        for p in files {
            let n = crate::benchmark::samples(&p).unwrap();
            println!(
                "{}: {n} encoded frames",
                p.file_name().unwrap().to_string_lossy()
            );
            assert!(n > 0);
        }
    }
    #[test]
    #[ignore = "requires native H.264 and HEVC encoders and FPV_TEST_DIR"]
    fn both_codecs() {
        let _dir = std::env::var("FPV_TEST_DIR").unwrap();
        let compressed = Feed::default();
        let camera = Feed::default();
        let mut yuv = vec![128; media::nv12::SIZE];
        yuv[..1920 * 1080].fill(235);
        compressed.publish(yuv);
        camera.publish([0, 0, 255, 255].repeat(1920 * 1080));
        let slots = [compressed.frame(), camera.frame(), None, None];
        for hevc in [false, true] {
            for i in 0..3 {
                let name = format!("codec-{}-{i}", if hevc { "hevc" } else { "avc" });
                let mut w = media::Recorder::new(
                    &output(&name, "mp4").unwrap(),
                    hevc,
                    12_000_000,
                    30,
                    i == 1,
                )
                .unwrap();
                for n in 0..30 {
                    let pts = n * 1000 / 30;
                    if i == 2 {
                        w.push_grid(&slots, pts).unwrap()
                    } else {
                        w.push(&slots[i].as_ref().unwrap().pixels, pts).unwrap()
                    }
                }
                w.finish().unwrap();
            }
        }
    }
    #[test]
    #[ignore = "requires packaged decoder, four H.264 fixtures and native MP4 encoders"]
    fn race() {
        let dir = std::env::var("FPV_FIXTURES").unwrap();
        let _ = std::env::var("FPV_TEST_DIR").unwrap();
        let feeds: Vec<_> = (0..4).map(|_| Arc::new(Feed::default())).collect();
        let p = Profile::default();
        let writers: Vec<_> = (0..5)
            .map(|i| {
                record(
                    if i == 4 {
                        feeds.clone()
                    } else {
                        vec![feeds[i].clone()]
                    },
                    p,
                    format!("Test-{i}"),
                    Default::default(),
                )
            })
            .collect();
        let sources: Vec<_> = feeds
            .iter()
            .enumerate()
            .map(|(i, f)| connect(format!("demo:{dir}/channel-{}.h264", i + 1), f.clone(), p))
            .collect();
        thread::sleep(Duration::from_secs(8));
        for w in &writers {
            w.stop()
        }
        for s in &sources {
            s.stop()
        }
        for w in writers {
            w.join().unwrap()
        }
        for s in sources {
            s.join().unwrap()
        }
        for feed in feeds {
            let n = feed.count.load(Relaxed);
            println!("{n} frames");
            assert_eq!(n, 150);
        }
    }
}
