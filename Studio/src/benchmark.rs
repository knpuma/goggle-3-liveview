//! Exercise the real encoder and mosaic without selecting a user's camera.
//! Time begins after codec initialization. A bounded queue models backpressure.
//! Count samples in finalized MP4 files instead of assuming every push arrived.
use crate::{
    engine::{self, Frame, Profile, SIZE},
    media::Recorder,
};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const STREAMS: usize = 5;
const FPS: u64 = 30;
const SECONDS: u64 = 5;
const TARGET: u64 = FPS * SECONDS;
type Res<T> = Result<T, String>;

#[cfg(target_os = "macos")]
pub(crate) fn available(path: &Path) -> Option<u64> {
    let p = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let mut info = std::mem::MaybeUninit::uninit();
    // statfs initializes the complete structure on success.
    unsafe {
        if libc::statfs(p.as_ptr(), info.as_mut_ptr()) != 0 {
            return None;
        }
        let info = info.assume_init();
        info.f_bavail.checked_mul(u64::from(info.f_bsize))
    }
}
#[cfg(windows)]
pub(crate) fn available(path: &Path) -> Option<u64> {
    use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(
            path: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let p: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    if p[..p.len() - 1].contains(&0) {
        return None;
    }
    let mut bytes = 0u64;
    let ok = unsafe { GetDiskFreeSpaceExW(p.as_ptr(), &mut bytes, null_mut(), null_mut()) };
    (ok != 0).then_some(bytes)
}

/// Approximate full minutes for the aggregate bitrate of all selected writers.
/// Reserve 1 GiB for the OS and MP4 finalization.
pub fn remaining(free_bytes: u64, bitrate_bps: u64) -> Option<u64> {
    if bitrate_bps == 0 {
        return None;
    }
    let usable = free_bytes.saturating_sub(1 << 30);
    Some(usable.saturating_mul(8) / bitrate_bps / 60)
}

struct Scratch(PathBuf);
impl Scratch {
    fn new(es: bool) -> Res<Self> {
        let dir = engine::directory();
        fs::create_dir_all(&dir).map_err(engine::err)?;
        if available(&dir).is_some_and(|n| n < 256 * 1024 * 1024) {
            return Err(if es {
                "Se necesitan 256 MB libres para la prueba."
            } else {
                "The test requires 256 MB of free space."
            }
            .into());
        }
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(engine::err)?
            .as_nanos();
        let folder = dir.join(format!(".fpv-bench-{}-{stamp}", std::process::id()));
        fs::create_dir(&folder).map_err(engine::err)?;
        Ok(Self(folder))
    }
    fn file(&self, i: usize) -> PathBuf {
        self.0.join(format!("{i}.mp4"))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        for i in 0..STREAMS {
            let _ = fs::remove_file(self.file(i));
        }
        let _ = fs::remove_dir(&self.0);
    }
}

// Read only box headers and the standard sample-size table. This benchmark
// writes a single video track, no audio and no fragmented movie segments.
pub(crate) fn samples(path: &Path) -> std::io::Result<u64> {
    let mut file = File::open(path)?;
    let mut end = file.metadata()?.len();
    let mut pos = 0u64;
    for tag in [b"moov", b"trak", b"mdia", b"minf", b"stbl", b"stsz"] {
        loop {
            if end.saturating_sub(pos) < 8 {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            file.seek(SeekFrom::Start(pos))?;
            let mut boxhead = [0u8; 8];
            file.read_exact(&mut boxhead)?;
            let n = u32::from_be_bytes(boxhead[0..4].try_into().unwrap());
            let (len, header) = match n {
                0 => (end - pos, 8),
                1 => {
                    let mut b = [0; 8];
                    file.read_exact(&mut b)?;
                    (u64::from_be_bytes(b), 16)
                }
                _ => (u64::from(n), 8),
            };
            if len < header || len > end - pos {
                return Err(std::io::ErrorKind::InvalidData.into());
            }
            if &boxhead[4..] == tag {
                end = pos + len;
                pos += header;
                break;
            }
            pos += len;
        }
    }
    if end - pos < 12 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut stsz = [0u8; 12];
    file.read_exact(&mut stsz)?;
    let count = u64::from(u32::from_be_bytes(stsz[8..].try_into().unwrap()));
    if count == 0 || count > TARGET || (stsz[4..8] == [0; 4] && end - pos < 12 + count * 4) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(count)
}

fn pattern(phase: usize) -> Arc<Frame> {
    let mut pixels = vec![0; SIZE];
    for (i, p) in pixels.chunks_exact_mut(4).enumerate() {
        let x = i % 1920 + phase * 37;
        let y = i / 1920;
        p.copy_from_slice(&[(x + y * 2) as u8, (x ^ y) as u8, (x / 3 + y) as u8, 255]);
    }
    Arc::new(Frame {
        spare: Default::default(),
        pixels,
        number: phase as u64,
        at: Instant::now(),
    })
}

type Inputs = [Option<Arc<Frame>>; 4];
fn measure(profile: Profile, tmp: &Scratch) -> Res<([u64; STREAMS], f64)> {
    let patterns: [_; 4] = std::array::from_fn(pattern);
    thread::scope(|scope| {
        let (ready, initialized) = mpsc::channel();
        let mut queues = Vec::new();
        let mut jobs = Vec::new();
        for index in 0..STREAMS {
            let path = tmp.file(index);
            let (tx, rx) = mpsc::sync_channel::<(u64, Inputs)>(2);
            queues.push(tx);
            let startup = ready.clone();
            jobs.push(scope.spawn(move || -> Res<u64> {
                let mut writer = Recorder::new(
                    &path,
                    profile.hevc,
                    profile.bitrate(),
                    FPS as u32,
                    index != 4,
                )?;
                startup.send(()).map_err(engine::err)?;
                drop(startup);
                for (tick, frames) in rx {
                    let pts = tick * 1000 / FPS;
                    if index == 4 {
                        writer.push_grid(&frames, pts)?;
                    } else {
                        writer.push(&frames[index].as_ref().unwrap().pixels, pts)?;
                    }
                }
                writer.finish()?;
                samples(&path).map_err(engine::err)
            }));
        }
        drop(ready);
        let all_ready = initialized.iter().count() == STREAMS;
        let start = Instant::now();
        if all_ready {
            let mut tick = 0;
            while tick < TARGET {
                let target = start + Duration::from_nanos(tick * 1_000_000_000 / FPS);
                thread::sleep(target.saturating_duration_since(Instant::now()));
                // Do not catch up by replaying missed ticks in a burst.
                tick =
                    tick.max((start.elapsed().as_nanos() * u128::from(FPS) / 1_000_000_000) as u64);
                if tick >= TARGET {
                    break;
                }
                let frames: Inputs =
                    std::array::from_fn(|i| Some(patterns[(i + tick as usize) % 4].clone()));
                for queue in &queues {
                    let _ = queue.try_send((tick, frames.clone()));
                }
                tick += 1;
            }
        }
        drop(queues);
        let mut counts = [0; STREAMS];
        let mut failures = Vec::new();
        for (i, handle) in jobs.into_iter().enumerate() {
            match handle
                .join()
                .map_err(|_| "Encoder stopped".to_string())
                .and_then(|r| r)
            {
                Ok(n) => counts[i] = n,
                Err(e) => failures.push(format!("#{} {e}", i + 1)),
            }
        }
        if !failures.is_empty() {
            return Err(failures.join(" · "));
        }
        Ok((counts, start.elapsed().as_secs_f64().max(SECONDS as f64)))
    })
}

pub fn run(profile: Profile, es: bool) -> Res<String> {
    let tmp = Scratch::new(es)?;
    let (counts,secs)=measure(profile,&tmp).map_err(|e|if es{
        format!("No se pudieron verificar los cinco MP4. Comprueba el códec y el espacio disponible. {e}")
    }else{
        format!("Could not verify all five MP4 files. Check the codec and free space. {e}")
    })?;
    let codec = if profile.hevc { "H.265" } else { "H.264" };
    let mbps = profile.bitrate() / 1_000_000;
    let drops = TARGET * STREAMS as u64 - counts.iter().sum::<u64>();
    let rates = counts.map(|n| format!("{:.1}", n as f64 / secs));
    let pilots = rates[..4].join(" · ");
    let mosaic = &rates[4];
    Ok(if es {
        format!(
            "1080p30 · {codec} · {mbps} Mb/s por vídeo\nPilotos 1–4 · {pilots} fps\nMosaico · {mosaic} fps · {drops} fotogramas perdidos de 750\n5 s de vídeo sintético. Incluye el cierre de los MP4. La carga de otras aplicaciones puede afectar al resultado. Comprueba las entradas reales, la decodificación y OBS antes de emitir."
        )
    } else {
        format!(
            "1080p30 · {codec} · {mbps} Mb/s per video\nPilots 1–4 · {pilots} fps\nMosaic · {mosaic} fps · {drops} dropped frames out of 750\n5 s of synthetic video including MP4 finalization. Other apps can affect results. Check live inputs, decoding and OBS before streaming."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn disk_estimate() {
        let free = available(&std::env::temp_dir()).unwrap();
        assert_eq!(remaining(free, 0), None);
        assert_eq!(remaining(1 << 30, 12_000_000), Some(0));
        assert_eq!(remaining((1 << 30) + 27_000_000_000, 60_000_000), Some(60));
    }
    #[test]
    #[ignore = "uses five native MP4 encoders"]
    fn encode_and_cleanup() {
        let tmp = Scratch::new(false).unwrap();
        let path = tmp.0.clone();
        let (counts, _) = measure(Profile::default(), &tmp).unwrap();
        assert!(counts.into_iter().all(|n| n > 0 && n <= TARGET));
        drop(tmp);
        assert!(!path.exists());
    }
}
