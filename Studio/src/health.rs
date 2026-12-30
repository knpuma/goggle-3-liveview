//! Low-frequency telemetry. Sampling never runs on a frame or UI thread.
use std::{
    sync::{Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

#[cfg(target_os = "macos")]
#[path = "health/mac.rs"]
mod platform;
#[cfg(windows)]
#[path = "health/win.rs"]
mod platform;

// Writers register a weak reference once per file. File size queries run on
// the existing telemetry worker, never on a frame producer or the UI thread.
use std::{
    path::PathBuf,
    sync::{
        Arc, Weak,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};
static OUTPUTS: Mutex<Vec<Weak<FileRate>>> = Mutex::new(Vec::new());
pub struct FileRate {
    path: PathBuf,
    start: Instant,
    bps: AtomicU64,
}
impl FileRate {
    pub fn track(path: PathBuf) -> Arc<Self> {
        let file = Arc::new(Self {
            path,
            start: Instant::now(),
            bps: AtomicU64::new(0),
        });
        let mut files = OUTPUTS.lock().unwrap();
        files.retain(|f| f.strong_count() > 0);
        files.push(Arc::downgrade(&file));
        file
    }
    pub fn bits(&self) -> Option<u64> {
        let value = self.bps.load(Relaxed);
        (value > 0).then_some(value)
    }
    fn sample(now: Instant) {
        let files: Vec<_> = OUTPUTS
            .lock()
            .unwrap()
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        for f in files {
            let elapsed = now.saturating_duration_since(f.start);
            if elapsed.as_secs() < 2 {
                continue;
            }
            // Some muxers defer updating file length until the file closes.
            // Ignore headers and use the nominal profile if no media is visible.
            if let Ok(metadata) = f.path.metadata()
                && metadata.len() > 65536
            {
                f.bps.store(
                    (metadata.len() as f64 * 8. / elapsed.as_secs_f64()) as u64,
                    Relaxed,
                );
            }
        }
    }
}

static HELPERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
pub struct Child(u32);
pub fn child(pid: u32) -> Child {
    HELPERS.lock().unwrap().push(pid);
    Child(pid)
}
impl Drop for Child {
    fn drop(&mut self) {
        HELPERS.lock().unwrap().retain(|&p| p != self.0);
    }
}

#[derive(Default, Clone, Copy)]
pub struct Reading {
    pub cpu: Option<f64>,
    pub ram: Option<u64>,
    pub gpu: Option<f64>,
    pub free: Option<u64>,
}

#[derive(Default)]
pub struct Monitor {
    rx: Option<mpsc::Receiver<Reading>>,
    pub reading: Reading,
}
impl Monitor {
    pub fn poll(&mut self, active: bool) {
        if !active {
            self.rx = None;
            self.reading = Reading::default();
            return;
        }
        let rx = self.rx.get_or_insert_with(|| {
            let (tx, rx) = mpsc::sync_channel(1);
            thread::spawn(move || {
                let cores = thread::available_parallelism().map_or(1, |n| n.get()) as f64;
                let mut gpu = platform::Gpu::new();
                let mut previous = Vec::new();
                let mut last = Instant::now();
                loop {
                    let mut pids = HELPERS.lock().unwrap().clone();
                    pids.push(std::process::id());
                    let now = Instant::now();
                    let elapsed = now.duration_since(last).as_secs_f64();
                    let tasks: Vec<_> = pids
                        .iter()
                        .filter_map(|&id| platform::task(id).map(|(cpu, ram)| (id, cpu, ram)))
                        .collect();
                    FileRate::sample(now);
                    let dir = crate::engine::directory();
                    let mut reading = Reading {
                        free: dir
                            .ancestors()
                            .find(|p| p.is_dir())
                            .and_then(crate::benchmark::available),
                        gpu: gpu.as_mut().and_then(|g| g.read()),
                        ..Default::default()
                    };
                    if !tasks.is_empty() && tasks.len() == pids.len() {
                        reading.ram = Some(tasks.iter().map(|t| t.2).sum::<u64>() >> 20);
                        reading.cpu = cpu(&previous, &tasks, elapsed, cores);
                    }
                    last = now;
                    previous = tasks;
                    if tx.send(reading).is_err() {
                        break;
                    }
                    thread::sleep(Duration::from_secs(1));
                }
            });
            rx
        });
        if let Ok(r) = rx.try_recv() {
            self.reading = r;
        }
    }
}
type Task = (u32, f64, u64);
fn cpu(before: &[Task], after: &[Task], dt: f64, cores: f64) -> Option<f64> {
    if dt <= 0. || before.len() != after.len() {
        return None;
    }
    let mut total = 0.;
    for (&(a, x, _), &(b, y, _)) in before.iter().zip(after) {
        if a != b || y < x {
            return None;
        }
        total += y - x;
    }
    Some((100. * total / (dt * cores)).clamp(0., 100.))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn totals_and_pid_changes() {
        assert_eq!(
            cpu(&[(1, 0., 0), (3, 2., 0)], &[(1, 1., 0), (3, 3., 0)], 1., 4.),
            Some(50.)
        );
        assert_eq!(cpu(&[(1, 1., 0)], &[(2, 3., 0)], 1., 4.), None);
        assert_eq!(cpu(&[(1, 1., 0)], &[(1, 0., 0)], 1., 4.), None);
    }
    #[test]
    fn native_resources() {
        let mut g = platform::Gpu::new();
        let process = platform::task(std::process::id()).unwrap();
        assert!(process.1 > 0);
        let sample = g.as_mut().and_then(|g| g.read());
        println!("RSS {} MiB, GPU {sample:?}", process.1 >> 20);
        assert!(sample.is_none_or(|v| (0.0..=100.0).contains(&v)));
    }
}
