//! A stalled child must not keep the recorder waiting on a full pipe.
//! The watchdog owns a handle to the child, never a borrowed PID.
use super::{Res, err};
use std::{
    io::Write,
    process::{Child, ChildStdin},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::*},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub(super) struct Mux {
    process: Arc<Mutex<Child>>,
    pipe: Option<ChildStdin>,
    // Odd values mark a pending write. An unchanged odd value for a full
    // guard interval means that the very same write is still blocked.
    progress: Arc<AtomicU64>,
    guard: Option<JoinHandle<()>>,
}
impl Mux {
    pub(super) fn new(mut child: Child) -> Self {
        let pipe = child.stdin.take();
        let process = Arc::new(Mutex::new(child));
        let progress = Arc::new(AtomicU64::new(0));
        let guard = {
            let process = process.clone();
            let progress = progress.clone();
            thread::spawn(move || {
                let mut last = 0;
                loop {
                    thread::park_timeout(Duration::from_secs(2));
                    let current = progress.load(Acquire);
                    if current == u64::MAX {
                        break;
                    }
                    if current == last && current % 2 == 1 {
                        let _ = process.lock().unwrap().kill();
                        break;
                    }
                    last = current;
                }
            })
        };
        Self {
            process,
            pipe,
            progress,
            guard: Some(guard),
        }
    }
    pub(super) fn write(&mut self, data: &[u8]) -> Res<()> {
        self.progress.fetch_add(1, Release);
        let result = self.pipe.as_mut().unwrap().write_all(data).map_err(err);
        self.progress.fetch_add(1, Release);
        result
    }
    pub(super) fn finish(&mut self) -> Res<()> {
        drop(self.pipe.take());
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(5) {
            if let Some(status) = self.process.lock().unwrap().try_wait().map_err(err)? {
                return if status.success() {
                    Ok(())
                } else {
                    Err("MP4 · H.264".into())
                };
            }
            thread::sleep(Duration::from_millis(10));
        }
        Err("MP4 · Tiempo agotado / Timeout".into())
    }
    pub(super) fn close(&mut self) {
        drop(self.pipe.take());
        self.progress.store(u64::MAX, Release);
        if let Some(guard) = self.guard.take() {
            guard.thread().unpark();
            let _ = guard.join();
        }
        let mut p = self.process.lock().unwrap();
        if !matches!(p.try_wait(), Ok(Some(_))) {
            let _ = p.kill();
            let _ = p.wait();
        }
    }
}
