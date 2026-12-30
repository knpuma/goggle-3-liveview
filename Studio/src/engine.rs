//! One producer per input. The preview and recorders share immutable frames.
//! No consumer can build an unbounded queue or block a USB read.
use crate::{input, media, replay::Replay, tiles};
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
pub struct Frame {
    pub pixels: Vec<u8>,
    pub number: u64,
    pub at: Instant,
}
#[derive(Default)]
pub struct Feed {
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
        if pixels.len() != SIZE {
            return None;
        }
        let at = Instant::now();
        let number = self.count.fetch_add(1, Relaxed) + 1;
        let frame = Arc::new(Frame { pixels, number, at });
        if let Some(tx) = self.writer.lock().unwrap().as_ref() {
            let _ = tx.try_send(frame.clone());
        }
        let old = self.latest.lock().unwrap().replace(frame)?;
        if at.duration_since(old.at) > Duration::from_millis(500) {
            self.cuts.fetch_add(1, Relaxed);
        }
        Arc::try_unwrap(old).ok().map(|f| f.pixels)
    }
    pub fn clear(&self) {
        *self.latest.lock().unwrap() = None;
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
                "bgra",
                "-vf",
                "scale=1920:1080",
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
            let mut pixels = vec![0; SIZE];
            while !flag.load(Acquire) && out.read_exact(&mut pixels).is_ok() {
                pixels = f.publish(pixels).unwrap_or_else(|| vec![0; SIZE]);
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
pub fn mosaic(frames: &[Option<Arc<Frame>>], canvas: &mut [u8]) {
    assert_eq!(canvas.len(), SIZE);
    for i in 0..4 {
        if let Some(Some(f)) = frames.get(i) {
            // Distinct immutable input and exclusive output of known dimensions.
            unsafe {
                tiles::fpv_tile(
                    f.pixels.as_ptr(),
                    f.pixels.len(),
                    canvas.as_mut_ptr(),
                    canvas.len(),
                    7680,
                    i as u32,
                    1,
                );
            }
        } else {
            for row in canvas.chunks_exact_mut(7680).skip(i / 2 * 540).take(540) {
                row[i % 2 * 3840..i % 2 * 3840 + 3840].fill(0)
            }
        }
    }
}
pub fn record(feeds: Vec<Arc<Feed>>, p: Profile, name: String, skipped: Arc<AtomicU64>) -> Work {
    let single = if feeds.len() == 1 {
        let (sender, receiver) = std::sync::mpsc::sync_channel(10);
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
        let mut canvas = if feeds.len() > 1 {
            vec![0; SIZE]
        } else {
            Vec::new()
        };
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
            let frames: Vec<_> = if let Some(rx) = &single {
                let Ok(next) = rx.recv_timeout(Duration::from_millis(40)) else {
                    continue;
                };
                vec![Some(next)]
            } else {
                thread::sleep(tick.saturating_duration_since(Instant::now()));
                tick = (tick + interval).max(Instant::now());
                feeds.iter().map(|f| f.frame()).collect()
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
                )?);
                start = if single.is_some() { at } else { Instant::now() };
            }
            let pixels = if feeds.len() == 1 {
                &frames[0].as_ref().unwrap().pixels
            } else {
                mosaic(&frames, &mut canvas);
                &canvas
            };
            let enc = encoder.as_mut().unwrap();
            if let Err(e) = enc.push(
                pixels,
                if single.is_some() {
                    at.saturating_duration_since(start)
                } else {
                    start.elapsed()
                }
                .as_millis() as u64,
            ) {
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
    let mut rgba = frame.pixels.clone();
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255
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
        let mut canvas = vec![5; SIZE];
        mosaic(&[None, f.frame(), None, None], &mut canvas);
        assert_eq!(canvas[0], 0);
        assert_eq!(canvas[3840], 4);
        assert_eq!(canvas[SIZE - 1], 0);
        f.clear();
        assert!(f.frame().is_none());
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
