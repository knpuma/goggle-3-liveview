//! One producer per input. The preview and recorders share immutable frames.
//! No consumer can build an unbounded queue or block a USB read.
use crate::{input, media, replay::Replay};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::*},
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
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../third_party/ffmpeg/ffmpeg")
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
#[derive(Default)]
pub struct Feed {
    spare: Arc<Spare>,
    writer: Mutex<Option<std::sync::mpsc::SyncSender<Arc<Frame>>>>,
    latest: Mutex<Option<Arc<Frame>>>,
    pub count: AtomicU64,
    pub cuts: AtomicU64,
    pub replay: Mutex<Replay>,
}
impl Feed {
    pub fn frame(&self) -> Option<Arc<Frame>> {
        self.latest
            .lock()
            .unwrap()
            .clone()
            .filter(|f| f.at.elapsed() < Duration::from_secs(2))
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
        let old = self.latest.lock().unwrap().replace(frame)?;
        if at.duration_since(old.at) > Duration::from_millis(500) {
            self.cuts.fetch_add(1, Relaxed);
        }
        drop(old);
        self.spare.lock().unwrap().take()
    }
    pub fn clear(&self) {
        *self.latest.lock().unwrap() = None;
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
}
impl Write for Link {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let n = self.pipe.write(b)?;
        if let Some(source) = &self.replay {
            source.replay.lock().unwrap().append(&b[..n])
        }
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.pipe.flush()
    }
}
pub fn connect(id: String, f: Arc<Feed>, p: Profile) -> Work {
    f.clear();
    f.count.store(0, Relaxed);
    f.cuts.store(0, Relaxed);
    Work::start(move |stop| {
        if id.starts_with("uvc:") {
            return media::capture(&id, move |buf| f.publish(buf), stop);
        }
        let mut c = decoder()?;
        c.args([
            "-filter_threads",
            "1",
            "-hwaccel",
            if p.hardware { "auto" } else { "none" },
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
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(err)?;
        let link = Link {
            pipe: proc.stdin.take().unwrap(),
            replay: (p.replay && id.starts_with("dji:")).then(|| f.clone()),
        };
        let mut out = proc.stdout.take().unwrap();
        let flag = stop.clone();
        let writer = thread::spawn(move || {
            #[cfg(any(test, feature = "ui-check"))]
            if let Some(path) = id.strip_prefix("demo:") {
                return std::io::copy(&mut std::fs::File::open(path).map_err(err)?, &mut { link })
                    .map(|_| ())
                    .map_err(err);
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
// Preserve the ten-frame burst allowance. The queue holds only references,
// and ten decoded NV12 frames occupy less than four BGRA frames.
const RECORD_DEPTH: usize = 10;
pub fn record(feeds: Vec<Arc<Feed>>, p: Profile, name: String, skipped: Arc<AtomicU64>) -> Work {
    let single = if feeds.len() == 1 {
        let (sender, receiver) = std::sync::mpsc::sync_channel(RECORD_DEPTH);
        *feeds[0].writer.lock().unwrap() = Some(sender);
        Some(receiver)
    } else {
        None
    };
    Work::start(move |stop| {
        struct Subscription(Option<Arc<Feed>>);
        impl Drop for Subscription {
            fn drop(&mut self) {
                if let Some(f) = &self.0 {
                    f.writer.lock().unwrap().take();
                }
            }
        }
        let _subscription = Subscription(single.as_ref().map(|_| feeds[0].clone()));
        let mut encoder: Option<media::Recorder> = None;

        let mut last = [0u64; 4];
        let mut start = Instant::now();
        let mut tick = start;
        let interval = Duration::from_secs_f64(1.0 / 30.);
        loop {
            if stop.load(Acquire) {
                if let Some(rx) = &single {
                    feeds[0].writer.lock().unwrap().take();
                    if let Some(enc) = encoder.as_mut() {
                        for f in rx.try_iter() {
                            enc.push(
                                &f.pixels,
                                f.at.saturating_duration_since(start).as_millis() as u64,
                            )?;
                        }
                    }
                }
                break;
            }
            let frames: [Option<Arc<Frame>>; 4] = if let Some(rx) = &single {
                let Ok(next) = rx.recv_timeout(Duration::from_millis(40)) else {
                    continue;
                };
                [Some(next), None, None, None]
            } else {
                thread::sleep(tick.saturating_duration_since(Instant::now()));
                tick = (tick + interval).max(Instant::now());
                std::array::from_fn(|i| feeds.get(i).and_then(|f| f.frame()))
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
            if (single.is_some() && numbers == last)
                || (single.is_none() && at.elapsed() > Duration::from_millis(65))
            {
                continue;
            }
            for (prev, n) in last.into_iter().zip(numbers) {
                if prev > 0 {
                    skipped.fetch_add(n.saturating_sub(prev + 1), Relaxed);
                }
            }
            last = numbers;
            if p.minutes > 0 && start.elapsed().as_secs() >= u64::from(p.minutes) * 60 {
                if let Some(enc) = encoder.take() {
                    enc.finish()?;
                }
            }
            if encoder.is_none() {
                encoder = Some(media::Recorder::new(
                    &output(&name, "mp4")?,
                    p.hevc,
                    p.bitrate(),
                    30,
                    single.is_some() && frames[0].as_ref().is_some_and(|f| f.pixels.len() == SIZE),
                )?);
                start = if single.is_some() { at } else { Instant::now() };
            }
            let enc = encoder.as_mut().unwrap();
            let result = if single.is_some() {
                enc.push(
                    &frames[0].as_ref().unwrap().pixels,
                    at.saturating_duration_since(start).as_millis() as u64,
                )
            } else {
                enc.push_grid(&frames, start.elapsed().as_millis() as u64)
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
        let held = f.frame().unwrap();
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
