// Single-service USB ADB client for the Eyepiece v1 video socket. No shell,
// file service, driver changes or network listener. Requires a device that
// already accepts the session. A challenge or TLS request stops setup.
use super::{Arc, Duration, Fault, Instant, MaybeFuture, Mutex, Stats};
use nusb::{
    descriptors::TransferType,
    io::{EndpointRead, EndpointWrite},
    transfer::{Bulk, Direction, In, Out},
};
use std::io::{self, Read, Write};
const LIMIT: usize = 256 * 1024;
const WAIT: Duration = Duration::from_secs(2);
type Result<T> = std::result::Result<T, Fault>;

fn sum(data: &[u8]) -> u32 {
    data.iter().map(|&v| u32::from(v)).sum()
}
fn header(cmd: &[u8; 4], a: u32, b: u32, data: &[u8]) -> [u8; 24] {
    let code = u32::from_le_bytes(*cmd);
    let mut h = [0; 24];
    for (field, v) in h
        .chunks_exact_mut(4)
        .zip([code, a, b, data.len() as u32, sum(data), !code])
    {
        field.copy_from_slice(&v.to_le_bytes());
    }
    h
}
fn word(data: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap())
}
fn read_packet(rx: &mut impl Read, data: &mut Vec<u8>) -> Result<([u8; 4], u32, u32)> {
    let mut h = [0; 24];
    rx.read_exact(&mut h).map_err(|_| Fault::Usb)?;
    let len = word(&h, 12) as usize;
    if len > LIMIT || word(&h, 0) != !word(&h, 20) {
        return Err(Fault::Usb);
    }
    data.resize(len, 0);
    rx.read_exact(data).map_err(|_| Fault::Usb)?;
    if word(&h, 16) != sum(data) {
        return Err(Fault::Usb);
    }
    Ok((h[..4].try_into().unwrap(), word(&h, 4), word(&h, 8)))
}

trait PacketWrite: Write {
    fn end(&mut self) -> io::Result<()>;
}
impl PacketWrite for EndpointWrite<Bulk> {
    fn end(&mut self) -> io::Result<()> {
        self.flush_end()
    }
}

struct Transport<R, W> {
    rx: R,
    tx: W,
    remote: u32,
    max: usize,
    packet: Vec<u8>,
    input: Vec<u8>,
    stats: Arc<Mutex<Stats>>,
}
impl<R: Read, W: PacketWrite> Transport<R, W> {
    fn send(&mut self, cmd: &[u8; 4], a: u32, b: u32, data: &[u8]) -> Result<()> {
        self.tx
            .write_all(&header(cmd, a, b, data))
            .and_then(|_| self.tx.end())
            .map_err(|_| Fault::Usb)?;
        if !data.is_empty() {
            self.tx
                .write_all(data)
                .and_then(|_| self.tx.end())
                .map_err(|_| Fault::Usb)?;
        }
        Ok(())
    }
    fn connect(rx: R, tx: W, stats: Arc<Mutex<Stats>>) -> Result<Self> {
        let mut s = Self {
            rx,
            tx,
            remote: 0,
            max: 0,
            packet: vec![],
            input: vec![],
            stats,
        };
        s.send(b"CNXN", 0x01000000, LIMIT as u32, b"host::\0")?;
        let (tag, version, max) = read_packet(&mut s.rx, &mut s.packet)?;
        if &tag == b"AUTH" || &tag == b"STLS" {
            return Err(Fault::Authorization);
        }
        if &tag != b"CNXN" || !(0x01000000..=0x01000001).contains(&version) || max < 4096 {
            return Err(Fault::Usb);
        }
        let banner = String::from_utf8_lossy(&s.packet).to_ascii_lowercase();
        if !banner.starts_with("device::")
            || !(banner.contains("e3t_zv902") || banner.contains("goggles3"))
        {
            return Err(Fault::Receiver);
        }
        s.max = LIMIT.min(max as usize);
        s.send(b"OPEN", 1, 0, b"tcp:42420\0")?;
        let (tag, remote, local) = read_packet(&mut s.rx, &mut s.packet)?;
        // An authorized USB link can appear before the receiver starts
        // listening. Only a clean refusal of this specific video socket is transient.
        if &tag == b"CLSE" && local == 1 && remote == 0 && s.packet.is_empty() {
            return Err(Fault::Starting);
        }
        if &tag != b"OKAY" || local != 1 || remote == 0 {
            return Err(Fault::Receiver);
        }
        s.remote = remote;
        s.stats.lock().unwrap().phase = super::Phase::Negotiate;
        s.write_stream(&[69, 80, 4, 0, 8, 0, 0, 0, 128, 7, 56, 4, 0, 100, 0, 0])?;
        let start = Instant::now();
        while !s.stats.lock().unwrap().connected {
            if start.elapsed() > WAIT || s.event()? {
                return Err(Fault::Receiver);
            }
        }
        Ok(s)
    }
    fn event(&mut self) -> Result<bool> {
        let (tag, peer, local) = read_packet(&mut self.rx, &mut self.packet)?;
        if peer != self.remote || local != 1 {
            return Err(Fault::Usb);
        }
        if &tag == b"OKAY" && self.packet.is_empty() {
            return Ok(true);
        }
        if &tag != b"WRTE" || self.packet.is_empty() {
            return Err(Fault::Usb);
        }
        self.send(b"OKAY", 1, self.remote, &[])?;
        self.input.extend_from_slice(&self.packet);
        let mut view = self.input.as_slice();
        while view.len() >= 8 {
            let size = word(view, 4) as usize;
            if &view[..2] != b"EP" || size > LIMIT {
                return Err(Fault::Usb);
            }
            if view.len() < 8 + size {
                break;
            }
            let data = &view[8..8 + size];
            match (view[2], size) {
                (0x85, 12) if word(data, 0) == 1 => self.stats.lock().unwrap().connected = true,
                (0x84, 40) => {
                    let time = |i: usize| u64::from_le_bytes(data[i..i + 8].try_into().unwrap());
                    let (start, end) = (time(8), time(16));
                    if end >= start && end > 0 && end - start < 4_000_000 {
                        self.stats.lock().unwrap().confirm(
                            time(0),
                            (end - start) as f32 / 1000.,
                            word(data, 36),
                        );
                    }
                }
                _ => {}
            }
            view = &view[8 + size..];
        }
        self.input.drain(..self.input.len() - view.len());
        Ok(false)
    }
    fn write_stream(&mut self, data: &[u8]) -> Result<()> {
        for chunk in data.chunks(self.max) {
            self.send(b"WRTE", 1, self.remote, chunk)?;
            let start = Instant::now();
            while !self.event()? {
                if start.elapsed() > WAIT {
                    return Err(Fault::Usb);
                }
            }
        }
        Ok(())
    }
}

pub(in crate::sim) struct Receiver {
    stream: Transport<EndpointRead<Bulk>, EndpointWrite<Bulk>>,
    buf: Vec<u8>,
}
impl Receiver {
    pub fn open(info: nusb::DeviceInfo, stats: Arc<Mutex<Stats>>) -> Result<Self> {
        let dev = info.open().wait().map_err(|_| Fault::Usb)?;
        let config = dev.active_configuration().map_err(|_| Fault::Usb)?;
        let mut candidates = config.interface_alt_settings().filter(|i| {
            (
                i.class(),
                i.subclass(),
                i.protocol(),
                i.alternate_setting(),
                i.num_endpoints(),
            ) == (0xff, 0x42, 1, 0, 2)
        });
        let desc = candidates.next().ok_or(Fault::Usb)?;
        if candidates.next().is_some() {
            return Err(Fault::Usb);
        }
        let endpoint = |dir| {
            desc.endpoints()
                .find(|e| e.transfer_type() == TransferType::Bulk && e.direction() == dir)
                .map(|e| e.address())
                .ok_or(Fault::Usb)
        };
        let itf = dev
            .claim_interface(desc.interface_number())
            .wait()
            .map_err(|_| Fault::Usb)?;
        let rx = itf
            .endpoint::<Bulk, In>(endpoint(Direction::In)?)
            .map_err(|_| Fault::Usb)?;
        let tx = itf
            .endpoint::<Bulk, Out>(endpoint(Direction::Out)?)
            .map_err(|_| Fault::Usb)?;
        let stream = Transport::connect(
            EndpointRead::new(rx, LIMIT).with_read_timeout(WAIT),
            EndpointWrite::new(tx, LIMIT).with_write_timeout(WAIT),
            stats,
        )?;
        Ok(Self {
            stream,
            buf: vec![0; 20],
        })
    }
    pub fn poll(&mut self) -> Result<()> {
        Ok(())
    }
    pub fn frame(&mut self, data: &[u8], key: bool) -> Result<()> {
        if data.is_empty() || data.len() > (4 << 20) - 12 {
            return Err(Fault::Usb);
        }
        let pts = self.stream.stats.lock().unwrap().issue();
        self.buf.truncate(20);
        self.buf[..4].copy_from_slice(&[69, 80, 1, key as u8]);
        self.buf[4..8].copy_from_slice(&((data.len() + 12) as u32).to_le_bytes());
        self.buf[8..16].copy_from_slice(&pts.to_le_bytes());
        self.buf.extend_from_slice(data);
        self.stream.write_stream(&self.buf)?;
        self.stream.stats.lock().unwrap().sent(data.len());
        Ok(())
    }
}
impl Drop for Receiver {
    fn drop(&mut self) {
        let _ = self.stream.send(b"CLSE", 1, self.stream.remote, &[]);
        self.stream.stats.lock().unwrap().connected = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    impl PacketWrite for Vec<u8> {
        fn end(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    fn pkt(tag: &[u8; 4], a: u32, b: u32, body: &[u8]) -> Vec<u8> {
        [header(tag, a, b, body).as_slice(), body].concat()
    }
    #[test]
    fn only_a_closed_video_socket_is_retryable() {
        let hello = pkt(
            b"CNXN",
            0x01000000,
            4096,
            b"device::ro.product.name=e3t_zv902;",
        );
        for (msg, fault) in [
            (
                [hello.clone(), pkt(b"CLSE", 0, 1, &[])].concat(),
                Fault::Starting,
            ),
            ([hello, pkt(b"CLSE", 0, 9, &[])].concat(), Fault::Receiver),
            (pkt(b"AUTH", 1, 0, &[1; 20]), Fault::Authorization),
        ] {
            assert_eq!(
                Transport::connect(msg.as_slice(), Vec::new(), Arc::default()).err(),
                Some(fault)
            );
        }
    }
    #[test]
    fn adb_refuses_other_devices_and_auth_challenges() {
        for incoming in [
            pkt(b"AUTH", 1, 0, &[1; 20]),
            pkt(b"STLS", 1, 0, &[]),
            pkt(
                b"CNXN",
                0x01000000,
                4096,
                b"device::ro.product.model=phone;",
            ),
            pkt(
                b"CNXN",
                0x01000000,
                4096,
                b"device::ro.product.model=goggles3;",
            ),
        ] {
            assert!(Transport::connect(incoming.as_slice(), Vec::new(), Arc::default()).is_err());
        }
        let mut bad = pkt(b"WRTE", 2, 1, b"bad");
        bad[24] = 0;
        assert!(read_packet(&mut &bad[..], &mut vec![]).is_err());
        bad[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(read_packet(&mut &bad[..], &mut vec![]).is_err());
    }
    #[test]
    fn adb_session_with_fragmented_receipts_and_chunked_video() {
        let ready = pkt(b"OKAY", 7, 1, &[]);
        let mut info = [0u8; 20];
        info[..9].copy_from_slice(&[69, 80, 0x85, 0, 12, 0, 0, 0, 1]);
        let mut report = [0; 48];
        report[..8].copy_from_slice(&[69, 80, 0x84, 0, 40, 0, 0, 0]);
        report[24..32].copy_from_slice(&2000u64.to_le_bytes());
        let incoming = [
            pkt(
                b"CNXN",
                0x01000000,
                4096,
                b"device::ro.product.name=e3t_zv902;",
            ),
            ready.clone(),
            pkt(b"WRTE", 7, 1, &info[..3]),
            ready.clone(),
            pkt(b"WRTE", 7, 1, &info[3..]),
            ready.clone(),
            pkt(b"WRTE", 7, 1, &report),
            ready.clone(),
            ready,
        ]
        .concat();
        let stats = Arc::new(Mutex::new(Stats::default()));
        let mut transport =
            Transport::connect(incoming.as_slice(), Vec::new(), stats.clone()).unwrap();
        stats.lock().unwrap().pending.push_back(0);
        transport.write_stream(&[17; 9000]).unwrap();
        assert_eq!(stats.lock().unwrap().received, 1);
        assert_eq!(stats.lock().unwrap().ms, 2.);
        let mut packets = transport.tx.as_slice();
        let mut data = vec![];
        let mut sizes = vec![];
        while !packets.is_empty() {
            let (tag, _, _) = read_packet(&mut packets, &mut data).unwrap();
            match &tag {
                b"WRTE" => sizes.push(data.len()),
                b"OPEN" => assert_eq!(data, b"tcp:42420\0"),
                b"CNXN" | b"OKAY" => {}
                _ => panic!("unexpected service"),
            }
        }
        assert_eq!(sizes, vec![16, 4096, 4096, 808]);
    }
}
