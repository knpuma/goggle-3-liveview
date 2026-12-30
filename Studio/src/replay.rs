use crate::engine::{Res, decoder, err, output};
use std::{collections::VecDeque, io::Write, process::Stdio, sync::Arc, time::Instant};
type Packet = Arc<[u8]>;
struct Unit {
    at: Instant,
    data: Packet,
    first: bool,
    headers: Option<[Packet; 2]>,
}
#[derive(Default)]
pub struct Replay {
    units: VecDeque<Unit>,
    size: usize,
    zeros: u32,
    partial: Vec<u8>,
    active: bool,
    sps: Option<Packet>,
    pps: Option<Packet>,
}
impl Replay {
    pub fn append(&mut self, bytes: &[u8]) {
        for &b in bytes {
            if b == 1 && self.zeros >= 2 {
                if self.active {
                    self.commit()
                }
                self.partial.clear();
                self.partial.extend_from_slice(&[0, 0, 0, 1]);
                self.active = true;
            } else if self.active {
                if self.partial.len() < 2 * 1024 * 1024 {
                    self.partial.push(b)
                } else {
                    self.active = false
                }
            }
            self.zeros = if b == 0 { (self.zeros + 1).min(3) } else { 0 }
        }
        self.trim()
    }
    fn commit(&mut self) {
        let n = &mut self.partial;
        while n.last() == Some(&0) {
            n.pop();
        }
        if n.len() < 6 || n[4] & 128 != 0 {
            return;
        }
        let kind = n[4] & 31;
        if kind == 7 {
            self.sps = (n.len() <= 4096).then(|| Arc::from(n.as_slice()));
            return;
        }
        if kind == 8 {
            self.pps = (n.len() <= 4096).then(|| Arc::from(n.as_slice()));
            return;
        }
        if !matches!(kind, 1 | 5) {
            return;
        }
        let first = n[5] & 128 != 0;
        let headers = if kind == 5 && first {
            self.sps.clone().zip(self.pps.clone()).map(|(a, b)| [a, b])
        } else {
            None
        };
        let unit = Unit {
            at: Instant::now(),
            data: Arc::from(n.as_slice()),
            headers,
            first,
        };
        self.size += unit.cost();
        self.units.push_back(unit);
        self.trim()
    }
    fn trim(&mut self) {
        while self.size > 60 * 1024 * 1024
            || self
                .units
                .front()
                .is_some_and(|u| u.at.elapsed().as_secs() >= 30)
        {
            self.size -= self.units.pop_front().unwrap().cost()
        }
    }
    pub fn snapshot(&mut self) -> Option<Vec<Packet>> {
        self.trim();
        let start = self.units.iter().position(|u| u.headers.is_some())?;
        let end = self.units.iter().rposition(|u| u.first)?;
        if end <= start {
            return None;
        }
        let mut out = Vec::new();
        for unit in self.units.range(start..end) {
            if let Some(h) = &unit.headers {
                out.extend(h.clone())
            }
            out.push(unit.data.clone())
        }
        Some(out)
    }
}
impl Unit {
    fn cost(&self) -> usize {
        self.data.len() + 128 + self.headers.as_ref().map_or(0, |h| h[0].len() + h[1].len())
    }
}
pub fn save(data: Vec<Packet>, slot: usize) -> Res<()> {
    let file = output(&format!("Replay-{slot}"), "mp4")?;
    let tmp = file.with_extension("tmp");
    let mut child = decoder()?
        .args([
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
    let mut stdin = child.stdin.take().unwrap();
    let result = data.iter().try_for_each(|part| stdin.write_all(part));
    drop(stdin);
    if !child.wait().map_err(err)?.success() || result.is_err() {
        let _ = std::fs::remove_file(tmp);
        return Err("MP4 · H.264".into());
    }
    std::fs::rename(tmp, file).map_err(err)
}
#[test]
fn keyframes_only() {
    let mut r = Replay::default();
    for x in [7, 8, 1, 5, 1, 1, 1] {
        r.append(&[0, 0]);
        r.append(&[1, x, 128]);
    }
    let s = r.snapshot().unwrap();
    assert_eq!(s.iter().map(|u| u[4]).collect::<Vec<_>>(), [7, 8, 5, 1]);
    r.append(&vec![4; 3 * 1024 * 1024]);
    assert!(r.partial.len() <= 2 * 1024 * 1024);
}
