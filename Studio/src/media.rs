//! Native USB video and MP4 writers. Every channel owns its capture thread and
//! each writer lives on the recording thread that created it.
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[path = "media/nv12.rs"]
pub(crate) mod nv12;
#[cfg(target_os = "macos")]
#[path = "media/mac.rs"]
mod platform;
#[cfg(windows)]
#[path = "media/win.rs"]
mod platform;

#[cfg(windows)]
pub(crate) use platform::display_adapter;
pub use platform::encoder_status;

const W: usize = 1920;
const H: usize = 1080;
const BYTES: usize = W * H * 4;
type Res<T> = Result<T, String>;

// Keep the short codes printed on capture labels in earlier FPV Studio
// releases. Always open the full native identifier, including when codes tie.
#[cfg(target_os = "macos")]
fn short_code(id: &str) -> String {
    let hash = id.bytes().fold(2166136261u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    format!("{:05X}", hash & 0xFFFFF)
}
#[cfg(windows)]
fn short_code(id: &str) -> String {
    use sha2::{Digest, Sha256};
    let hash = Sha256::digest(id.to_uppercase().as_bytes());
    format!("{:02X}{:02X}{:X}", hash[0], hash[1], hash[2] >> 4)
}
fn labels(mut pairs: Vec<(String, String)>) -> Vec<(String, String)> {
    pairs.retain(|(id, _)| !id.trim().is_empty());
    #[cfg(target_os = "macos")]
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    #[cfg(windows)]
    pairs.sort_by_cached_key(|(id, _)| id.to_uppercase());
    pairs.dedup_by(|a, b| {
        if cfg!(windows) {
            a.0.eq_ignore_ascii_case(&b.0)
        } else {
            a.0 == b.0
        }
    });
    let mut keys = std::collections::HashSet::new();
    pairs
        .into_iter()
        .map(|(id, name)| {
            let base = short_code(&id);
            let mut key = base.clone();
            let mut n = 1;
            while !keys.insert(key.clone()) {
                n += 1;
                key = format!("{base}-{n}");
            }
            (format!("uvc:{id}"), format!("UVC {key} · {}", name.trim()))
        })
        .collect()
}

pub fn cameras() -> Vec<(String, String)> {
    labels(platform::devices().unwrap_or_default())
}

pub fn capture(
    id: &str,
    frame: impl FnMut(Vec<u8>) -> Option<Vec<u8>> + Send + 'static,
    stop: Arc<AtomicBool>,
) -> Res<()> {
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let id = id
        .strip_prefix("uvc:")
        .filter(|s| !s.is_empty() && !s.contains('\0'))
        .ok_or("Invalid UVC ID")?;
    platform::capture(id, frame, stop)
}

type Grid = [Option<Arc<crate::engine::Frame>>; 4];
enum Video<'a> {
    Single(&'a [u8]),
    Grid(&'a Grid),
}

pub struct Recorder {
    sink: platform::Writer,
    last_ms: Option<u64>,
}

impl Recorder {
    pub fn new(path: &Path, hevc: bool, bitrate: u32, fps: u32, bgra: bool) -> Res<Self> {
        if !(1..=240).contains(&fps)
            || bitrate == 0
            || !path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
        {
            return Err("Invalid MP4 profile or path".into());
        }
        if path.try_exists().map_err(|e| e.to_string())? || path.is_symlink() {
            return Err("Recording file already exists".into());
        }
        Ok(Self {
            sink: platform::Writer::new(path, hevc, bitrate, fps, bgra)?,
            last_ms: None,
        })
    }
    pub fn push(&mut self, data: &[u8], pts_ms: u64) -> Res<()> {
        if data.len() != BYTES && data.len() != nv12::SIZE {
            return Err("Invalid frame".into());
        }
        self.submit(Video::Single(data), pts_ms)
    }
    pub fn push_grid(&mut self, frames: &Grid, pts_ms: u64) -> Res<()> {
        self.submit(Video::Grid(frames), pts_ms)
    }
    fn submit(&mut self, video: Video<'_>, pts_ms: u64) -> Res<()> {
        let pts = self.last_ms.map_or(pts_ms, |last| pts_ms.max(last + 1));
        if pts > i64::MAX as u64 / 10000 {
            return Err("Invalid frame or timestamp".into());
        }
        self.sink.push(video, pts as i64)?;
        self.last_ms = Some(pts);
        Ok(())
    }
    pub fn finish(self) -> Res<()> {
        if self.last_ms.is_none() {
            return Err("No frames to save".into());
        }
        self.sink.finish()
    }
}

// Input may be bottom up, strided, non-square PAL/NTSC or already 1080p.
// Sample only inside validated bounds. Cache the scaled columns per format.
struct Layout {
    w: usize,
    h: usize,
    #[cfg(target_os = "macos")]
    aspect: f64,
    ow: usize,
    oh: usize,
    cols: Vec<usize>,
}
impl Layout {
    fn new(w: usize, h: usize, aspect: f64) -> Res<Self> {
        if !(1..=8192).contains(&w) || !(1..=4320).contains(&h) {
            return Err("Invalid UVC frame dimensions".into());
        }
        let ratio =
            if aspect.is_finite() && aspect > 0. && (aspect * h as f64 - w as f64).abs() > 1. {
                aspect
            } else if matches!(w, 704 | 720) && matches!(h, 480 | 576) {
                4. / 3.
            } else {
                w as f64 / h as f64
            };
        let ow = ((H as f64 * ratio).round() as usize).clamp(1, W);
        let oh = ((W as f64 / ratio).round() as usize).clamp(1, H);
        Ok(Self {
            w,
            h,
            #[cfg(target_os = "macos")]
            aspect,
            ow,
            oh,
            cols: (0..ow).map(|x| x * w / ow * 4).collect(),
        })
    }
    #[cfg(test)]
    fn copy(&self, src: &[u8], offset: usize, pitch: isize) -> Res<Vec<u8>> {
        self.fill(src, offset, pitch, None)
    }
    fn fill(
        &self,
        src: &[u8],
        offset: usize,
        pitch: isize,
        reuse: Option<Vec<u8>>,
    ) -> Res<Vec<u8>> {
        let stride = pitch.unsigned_abs();
        let end = (self.h - 1).checked_mul(stride).and_then(|n| {
            if pitch < 0 {
                offset.checked_sub(n)
            } else {
                offset.checked_add(n)
            }
        });
        let last = src.len().checked_sub(self.w * 4);
        if stride < self.w * 4
            || last.is_none()
            || Some(offset) > last
            || end.is_none()
            || end > last
        {
            return Err("Incomplete UVC frame".into());
        }
        let mut out = reuse
            .filter(|buf| buf.len() == BYTES)
            .unwrap_or_else(|| vec![0; BYTES]);
        let left = (W - self.ow) / 2 * 4;
        let top = (H - self.oh) / 2;
        out[..top * W * 4].fill(0);
        out[(top + self.oh) * W * 4..].fill(0);
        let mut prev = None;
        for y in 0..self.oh {
            let sy = y * self.h / self.oh;
            let at = (top + y) * W * 4 + left;
            out[at - left..at].fill(0);
            out[at + self.ow * 4..(top + y + 1) * W * 4].fill(0);
            if prev == Some(sy) {
                out.copy_within(at - W * 4..at - W * 4 + self.ow * 4, at);
                continue;
            }
            prev = Some(sy);
            let start = if pitch < 0 {
                offset - sy * stride
            } else {
                offset + sy * stride
            };
            let row = &src[start..start + self.w * 4];
            let dest = &mut out[at..at + self.ow * 4];
            if self.w == self.ow {
                dest.copy_from_slice(row);
            } else {
                for (pixel, &x) in dest.chunks_exact_mut(4).zip(&self.cols) {
                    pixel.copy_from_slice(&row[x..x + 4]);
                }
            }
        }
        // Capture devices can return BGRX with any value in the X channel.
        for pixel in out.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identical_names_remain_distinct() {
        let ids = labels(
            ["a", "a", "b", "d", "c"]
                .map(|s| (s.to_owned(), "Dongle".to_owned()))
                .to_vec(),
        );
        assert_eq!(ids.len(), 4);
        assert_eq!(ids[0].0, "uvc:a");
        assert_ne!(ids[0].1, ids[1].1);
    }
    #[cfg(windows)]
    #[test]
    fn legacy_windows_label() {
        assert_eq!(short_code("abc"), "B5D40");
        assert_eq!(short_code("AbC"), short_code("abc"));
    }
    #[test]
    fn recycled_canvas_does_not_leak_previous_image() {
        let canvas = vec![192; BYTES];
        let ptr = canvas.as_ptr();
        let layout = Layout::new(1, 1, 1.).unwrap();
        let result = layout.fill(&[1, 2, 3, 4], 0, 4, Some(canvas)).unwrap();
        assert_eq!(result.as_ptr(), ptr);
        assert_eq!(&result[..4], &[0, 0, 0, 255]);
        assert_eq!(&result[420 * 4..421 * 4], &[1, 2, 3, 255]);
        assert_eq!(&result[BYTES - 4..], &[0, 0, 0, 255]);
    }
    #[test]
    fn analog_and_stride() {
        for h in [480, 576] {
            let l = Layout::new(720, h, 0.).unwrap();
            assert_eq!(l.ow, 1440);
            let pitch = 720 * 4 + 16;
            let mut s = vec![0; pitch * h];
            s[pitch * (h - 1)..pitch * h].fill(42);
            let f = l.copy(&s, pitch * (h - 1), -(pitch as isize)).unwrap();
            assert_eq!(&f[239 * 4..241 * 4], &[0, 0, 0, 255, 42, 42, 42, 255]);
            assert_eq!(f[(H - 1) * W * 4 + 240 * 4], 0);
            assert!(l.copy(&s, 0, -1).is_err());
            assert!(l.copy(&s, 0, isize::MAX).is_err());
            assert!(l.copy(&s[17..], 0, pitch as isize).is_err());
        }
    }
}
