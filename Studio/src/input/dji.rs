use super::*;
use std::collections::VecDeque;
#[cfg(any(windows, test))]
use std::net::UdpSocket;
struct Unit {
    key: u16,
    count: usize,
    next: usize,
    data: Vec<u8>,
    delayed: Vec<Option<Vec<u8>>>,
    bytes: usize,
}
#[derive(Default)]
pub(super) struct Video {
    session: u16,
    units: VecDeque<Unit>,
    pending: usize,
    spare: Vec<u8>,
}
fn xor(b: &[u8]) -> u8 {
    b[..7].iter().fold(0, |acc, v| acc ^ v)
}
impl Video {
    #[cfg(target_os = "macos")]
    pub(super) fn new(session: u16) -> Self {
        Self {
            session,
            ..Self::default()
        }
    }
    pub(super) fn handshake(&self) -> [u8; 48] {
        let mut b = [
            0x30, 0x80, 0, 0, 0, 0, 0, 0, 0xd0, 0xe9, 0x64, 0, 0x64, 0, 0xc0, 5, 0x14, 0, 0, 0x0a,
            0, 0x64, 0, 0x64, 0, 0xc0, 5, 0x14, 0, 0, 0x64, 0, 0x14, 0, 0x64, 0, 0xc0, 5, 0x14, 0,
            0, 0x64, 0, 1, 1, 4, 0x0a, 2,
        ];
        b[2..4].copy_from_slice(&self.session.to_le_bytes());
        b[7] = xor(&b);
        b
    }
    fn ack(&self, seq: u16) -> [u8; 30] {
        let mut b = [
            0x1e, 0x80, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0xd0, 0xe9, 0xd0, 0xe9, 0, 0, 0xd0,
            0xe9, 0xd8, 0xe9, 0, 0, 0, 0, 0, 0,
        ];
        b[2..4].copy_from_slice(&self.session.to_le_bytes());
        b[8..10].copy_from_slice(&seq.to_le_bytes());
        b[10..12].copy_from_slice(&seq.to_le_bytes());
        b[7] = xor(&b);
        b
    }
    pub(super) fn accept(
        &mut self,
        b: &[u8],
        sink: &mut impl Write,
        mut reply: impl FnMut(&[u8]) -> io::Result<usize>,
    ) -> io::Result<bool> {
        let word = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        if b.len() < 20
            || (word(0) & 0x7fff) as usize != b.len()
            || word(2) != self.session
            || b[6] != 2
            || b[7] != xor(b)
        {
            return Ok(false);
        }
        let count = (b[17] & 127) as usize;
        let part = ((b[17] >> 7) as usize) | ((word(18) as usize) << 1);
        if part >= count {
            return Ok(false);
        }
        let seq = word(4);
        let key = (seq & 0xfff8).wrapping_sub(8 * part as u16);
        let idx = if let Some(i) = self.units.iter().position(|u| u.key == key) {
            i
        } else {
            if self.units.len() == 32 {
                self.pending -= self.units.pop_front().unwrap().bytes;
            }
            self.units.push_back(Unit {
                key,
                next: 0,
                count,
                data: Vec::new(),
                delayed: Vec::new(),
                bytes: 0,
            });
            self.units.len() - 1
        };
        if self.units[idx].count != count {
            return Ok(false);
        }
        if part + 1 == count {
            reply(&self.ack(seq))?;
        }
        let u = &mut self.units[idx];
        if part < u.next || u.delayed.get(part).is_some_and(Option::is_some) {
            return Ok(false);
        }
        let payload = &b[20..];
        if count == 1 {
            u.next = 1;
            sink.write_all(payload)?;
            return Ok(true);
        }
        // Limit incomplete units per pilot even under sustained packet loss.
        if self.pending + payload.len() > 6 * 1024 * 1024 {
            self.pending -= self.units.remove(idx).unwrap().bytes;
            return Ok(false);
        }
        u.bytes += payload.len();
        self.pending += payload.len();
        if part != u.next {
            if u.delayed.is_empty() {
                u.delayed.resize_with(count, || None);
            }
            u.delayed[part] = Some(payload.to_vec());
            return Ok(false);
        }
        // The normal sequential path copies once into recycled storage.
        // Allocate individual fragments only when a packet was reordered.
        if u.next == 0 {
            u.data = std::mem::take(&mut self.spare);
            u.data.reserve((payload.len() * count).min(256 * 1024));
        }
        u.data.extend_from_slice(payload);
        u.next += 1;
        while let Some(bytes) = u.delayed.get_mut(u.next).and_then(Option::take) {
            u.data.extend_from_slice(&bytes);
            u.next += 1;
        }
        if u.next < count {
            return Ok(false);
        }
        sink.write_all(&u.data)?;
        self.pending -= u.bytes;
        u.bytes = 0;
        u.delayed = Vec::new();
        u.data.clear();
        let data = std::mem::take(&mut u.data);
        if data.capacity() <= 512 * 1024 && data.capacity() > self.spare.capacity() {
            self.spare = data;
        }
        Ok(true)
    }
}
#[cfg(any(windows, test))]
pub(super) fn receive(udp: UdpSocket, sink: &mut impl Write, stop: &AtomicBool) -> io::Result<()> {
    use std::hash::{BuildHasher, RandomState};
    let mut video = Video {
        session: RandomState::new().hash_one(udp.local_addr()?) as u16,
        ..Video::default()
    };
    udp.set_read_timeout(Some(Duration::from_millis(150)))?;
    udp.set_write_timeout(Some(Duration::from_millis(250)))?;
    let mut b = [0; 65536];
    let mut started = false;
    let mut next = Instant::now();
    while !stop.load(Ordering::Acquire) {
        if !started && Instant::now() >= next {
            udp.send(&video.handshake())?;
            next = Instant::now() + Duration::from_secs(1);
        }
        let n = match udp.recv(&mut b) {
            Ok(n) => n,
            Err(e) if timeout(&e) => continue,
            Err(e) => return Err(e),
        };
        started |= video.accept(&b[..n], sink, |ack| udp.send(ack))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn packet(id: u16, seq: u16, part: u8, count: u8) -> Vec<u8> {
        let mut b = vec![0; 21];
        b[0] = 21;
        b[1] = 0x80;
        b[2..4].copy_from_slice(&id.to_le_bytes());
        b[4..6].copy_from_slice(&seq.to_le_bytes());
        b[6] = 2;
        b[7] = xor(&b);
        b[17] = count | (part << 7);
        b[18] = part >> 1;
        b[20] = part + 1;
        b
    }
    #[test]
    fn out_of_order() {
        let mut v = Video {
            session: 0xdd3a,
            ..Video::default()
        };
        assert_eq!(v.handshake()[7], 0x57);
        let mut out = vec![];
        for b in [
            packet(1, 0, 0, 1),
            packet(v.session, 0, 1, 2),
            packet(v.session, 0, 1, 2),
            packet(v.session, 65528, 0, 2),
            packet(v.session, 0, 1, 2),
        ] {
            v.accept(&b, &mut out, |ack| {
                assert_eq!(ack[7], xor(ack));
                Ok(30)
            })
            .unwrap();
        }
        assert_eq!(out, [1, 2]);
    }
    #[test]
    fn mixed_fragment_order_and_buffer_reuse() {
        let mut v = Video::default();
        for i in 0..50 {
            let mut out = Vec::new();
            for part in [0, 2, 2, 3, 1, 1, 4, 5, 7, 6] {
                v.accept(
                    &packet(0, i * 64 + 8 * part, part as u8, 8),
                    &mut out,
                    |_| Ok(30),
                )
                .unwrap();
            }
            assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8]);
            assert_eq!(v.pending, 0);
            assert!(v.spare.capacity() >= 8);
            assert!(v.units.len() <= 32);
        }
    }
    #[test]
    fn local_udp_session() {
        let peer = UdpSocket::bind("127.0.0.1:0").unwrap();
        peer.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
        receiver.connect(peer.local_addr().unwrap()).unwrap();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            let task = s.spawn(|| {
                let mut out = vec![];
                receive(receiver, &mut out, &stop).unwrap();
                out
            });
            let mut b = [0; 48];
            let (len, src) = peer.recv_from(&mut b).unwrap();
            assert_eq!(len, 48);
            peer.send_to(&packet(u16::from_le_bytes([b[2], b[3]]), 8, 0, 1), src)
                .unwrap();
            assert_eq!(peer.recv_from(&mut b).unwrap().0, 30);
            assert_eq!(b[6], 4);
            stop.store(true, Ordering::Release);
            assert_eq!(task.join().unwrap(), [1]);
        })
    }
}
