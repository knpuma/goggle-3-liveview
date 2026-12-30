//! One IOUSBInterfaceInterface300 per selected RNDIS data interface. No
//! network settings or kernel driver are installed on the Mac.
use super::*;
use std::ffi::c_void;
use std::hash::{BuildHasher, RandomState};
use std::ptr::{null, null_mut};
use std::thread::sleep;
type Handle = *mut *const UsbTable;
#[repr(C)]
struct Uuid([u8; 16]);
#[repr(C)]
struct Plugin {
    reserved: *const c_void,
    query: unsafe extern "C" fn(*mut *const Plugin, Uuid, *mut Handle) -> i32,
    add_ref: *const c_void,
    release: unsafe extern "C" fn(*mut *const Plugin) -> u32,
}
#[repr(C)]
struct Request {
    direction: u8,
    command: u8,
    value: u16,
    index: u16,
    length: u16,
    data: *mut u8,
    done: u32,
}
// ABI from the macOS SDK's IOKit/usb/IOUSBLib.h. Skip unused vtable fields.
#[repr(C)]
struct UsbTable {
    base: [*const c_void; 3],
    release: unsafe extern "C" fn(Handle) -> u32,
    async_methods: [*const c_void; 4],
    open: unsafe extern "C" fn(Handle) -> i32,
    close: unsafe extern "C" fn(Handle) -> i32,
    descriptors: [*const c_void; 9],
    endpoint_count: unsafe extern "C" fn(Handle, *mut u8) -> i32,
    extra: [*const c_void; 4],
    control: unsafe extern "C" fn(Handle, u8, *mut Request) -> i32,
    control_async: *const c_void,
    pipe: unsafe extern "C" fn(Handle, u8, *mut u8, *mut u8, *mut u8, *mut u16, *mut u8) -> i32,
    other: [*const c_void; 12],
    read: unsafe extern "C" fn(Handle, u8, *mut u8, *mut u32, u32, u32) -> i32,
    write: unsafe extern "C" fn(Handle, u8, *mut u8, u32, u32, u32) -> i32,
}
const _: () = {
    assert!(std::mem::offset_of!(UsbTable, read) == 39 * size_of::<usize>());
    assert!(std::mem::offset_of!(UsbTable, pipe) == 26 * size_of::<usize>());
    assert!(std::mem::offset_of!(Request, done) == 16);
};
unsafe extern "C" {
    fn IOCreatePlugInInterfaceForService(
        service: u32,
        kind: CF,
        interface: CF,
        out: *mut *mut *const Plugin,
        score: *mut i32,
    ) -> i32;
    fn CFUUIDCreateFromUUIDBytes(allocator: CF, uuid: Uuid) -> CF;
}
struct Device {
    h: Handle,
    input: u8,
    output: u8,
    initialized: bool,
}
impl Drop for Device {
    fn drop(&mut self) {
        if self.initialized {
            let _ = self.send(&[3, 12, 4]);
        }
        unsafe {
            ((**self.h).close)(self.h);
            ((**self.h).release)(self.h);
        }
    }
}
fn check(rc: i32) -> io::Result<()> {
    if rc != 0 {
        return Err(invalid(&format!("DJI USB 0x{rc:08x}")));
    }
    Ok(())
}
impl Device {
    fn open(service: u32) -> io::Result<Self> {
        // The UUIDs are kIOUSBInterfaceUserClientTypeID, kIOCFPlugInInterfaceID,
        // kIOUSBInterfaceInterfaceID300, respectively.
        unsafe {
            let client = CFUUIDCreateFromUUIDBytes(
                null(),
                Uuid([
                    0x2d, 0x97, 0x86, 0xc6, 0x9e, 0xf3, 0x11, 0xd4, 0xad, 0x51, 0, 0x0a, 0x27, 5,
                    0x28, 0x61,
                ]),
            );
            let plugin = CFUUIDCreateFromUUIDBytes(
                null(),
                Uuid([
                    0xc2, 0x44, 0xe8, 0x58, 0x10, 0x9c, 0x11, 0xd4, 0x91, 0xd4, 0, 0x50, 0xe4,
                    0xc6, 0x42, 0x6f,
                ]),
            );
            let mut p = null_mut();
            let rc = IOCreatePlugInInterfaceForService(service, client, plugin, &mut p, &mut 0);
            CFRelease(client);
            CFRelease(plugin);
            check(rc)?;
            if p.is_null() {
                return Err(invalid("IOKit plugin unavailable"));
            }
            let mut h = null_mut();
            let rc = ((**p).query)(
                p,
                Uuid([
                    0xbc, 0xea, 0xad, 0xdc, 0x88, 0x4d, 0x4f, 0x27, 0x83, 0x40, 0x36, 0xd6, 0x9f,
                    0xab, 0x90, 0xf6,
                ]),
                &mut h,
            );
            ((**p).release)(p);
            check(rc)?;
            if h.is_null() {
                return Err(invalid("IOKit USB unavailable"));
            }
            if ((**h).open)(h) != 0 {
                ((**h).release)(h);
                return Err(invalid("DJI USB busy"));
            }
            let mut device = Device {
                h,
                input: 0,
                output: 0,
                initialized: false,
            };
            let mut n = 0;
            check(((**h).endpoint_count)(h, &mut n))?;
            for i in 1..=n {
                let (mut dir, mut kind) = (0, 0);
                if ((**h).pipe)(h, i, &mut dir, &mut 0, &mut kind, &mut 0, &mut 0) == 0 && kind == 2
                {
                    match dir {
                        1 => device.input = i,
                        0 => device.output = i,
                        _ => {}
                    }
                }
            }
            if device.input == 0 || device.output == 0 {
                return Err(invalid("RNDIS endpoints unavailable"));
            }
            Ok(device)
        }
    }
    fn control(&self, input: bool, data: &mut [u8]) -> io::Result<usize> {
        let mut req = Request {
            direction: if input { 0xa1 } else { 0x21 },
            command: input as u8,
            value: 0,
            index: 0,
            length: data.len() as u16,
            data: data.as_mut_ptr(),
            done: 0,
        };
        unsafe { check(((**self.h).control)(self.h, 0, &mut req))? }
        if req.done as usize > data.len() {
            return Err(invalid("USB control overflow"));
        }
        Ok(req.done as usize)
    }
    fn send(&self, words: &[u32]) -> io::Result<()> {
        let mut data: Vec<_> = words.iter().flat_map(|x| x.to_le_bytes()).collect();
        self.control(false, &mut data).map(|_| ())
    }
    fn exchange(&self, words: &[u32], buf: &mut [u8]) -> io::Result<usize> {
        self.send(words)?;
        sleep(Duration::from_millis(20));
        let n = self.control(true, buf)?;
        if n < 16
            || le(buf, 0) != (words[0] | 0x80000000)
            || !(16..=n).contains(&(le(buf, 4) as usize))
            || le(buf, 8) != words[2]
            || le(buf, 12) != 0
        {
            return Err(invalid("RNDIS negotiation failed"));
        }
        Ok(le(buf, 4) as usize)
    }
    fn initialize(&mut self) -> io::Result<[u8; 6]> {
        self.exchange(&[2, 24, 1, 1, 0, 0x4000], &mut [0; 256])?;
        self.initialized = true;
        self.exchange(&[5, 32, 2, 0x1010e, 4, 20, 0, 0x2f], &mut [0; 64])?;
        let mut buf = [0; 64];
        let n = self.exchange(&[4, 28, 3, 0x1010102, 0, 0, 0], &mut buf)?;
        let offset = 8 + le(&buf, 20) as usize;
        if n < 30 || le(&buf, 16) != 6 || offset + 6 > n {
            return Err(invalid("RNDIS address unavailable"));
        }
        Ok(buf[offset..offset + 6].try_into().unwrap())
    }
    fn write(&self, data: &[u8]) -> io::Result<usize> {
        let mut b = [0; 256];
        let n = data.len() + 44;
        if n > b.len() {
            return Err(invalid("USB packet too long"));
        }
        b[0] = 1;
        b[4..8].copy_from_slice(&(n as u32).to_le_bytes());
        b[8] = 36;
        b[12] = data.len() as u8;
        b[44..n].copy_from_slice(data);
        unsafe {
            check(((**self.h).write)(
                self.h,
                self.output,
                b.as_mut_ptr(),
                n as u32,
                500,
                500,
            ))?
        }
        Ok(data.len())
    }
    fn read<'a>(&self, data: &'a mut [u8]) -> io::Result<&'a [u8]> {
        let mut n = data.len() as u32;
        let rc =
            unsafe { ((**self.h).read)(self.h, self.input, data.as_mut_ptr(), &mut n, 250, 250) };
        if matches!(rc as u32, 0xe00002d6 | 0xe0004051) {
            return Ok(&[]);
        }
        check(rc)?;
        Ok(data.get(..n as usize).unwrap_or_default())
    }
}

fn le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap())
}
const LOCAL: [u8; 4] = [192, 168, 60, 1];
const PEER: [u8; 4] = [192, 168, 60, 2];
fn arp(host: [u8; 6], peer: Option<[u8; 6]>) -> [u8; 42] {
    let mut b = [0; 42];
    b[..6].copy_from_slice(&peer.unwrap_or([255; 6]));
    b[6..12].copy_from_slice(&host);
    b[12..22].copy_from_slice(&[
        8,
        6,
        0,
        1,
        8,
        0,
        6,
        4,
        0,
        if peer.is_some() { 2 } else { 1 },
    ]);
    b[22..28].copy_from_slice(&host);
    b[28..32].copy_from_slice(&LOCAL);
    b[32..38].copy_from_slice(&peer.unwrap_or_default());
    b[38..].copy_from_slice(&PEER);
    b
}
fn udp(host: [u8; 6], peer: [u8; 6], payload: &[u8]) -> Vec<u8> {
    let mut b = vec![0; 42 + payload.len()];
    b[..6].copy_from_slice(&peer);
    b[6..12].copy_from_slice(&host);
    b[12] = 8;
    b[14] = 0x45;
    b[16..18].copy_from_slice(&((28 + payload.len()) as u16).to_be_bytes());
    b[22] = 64;
    b[23] = 17;
    b[26..30].copy_from_slice(&LOCAL);
    b[30..34].copy_from_slice(&PEER);
    let mut sum: u32 = b[14..34]
        .chunks_exact(2)
        .map(|w| u16::from_be_bytes([w[0], w[1]]) as u32)
        .sum();
    while sum > 65535 {
        sum = (sum & 65535) + (sum >> 16)
    }
    b[24..26].copy_from_slice(&(!(sum as u16)).to_be_bytes());
    b[34..36].copy_from_slice(&12346u16.to_be_bytes());
    b[36..38].copy_from_slice(&9003u16.to_be_bytes());
    b[38..40].copy_from_slice(&((8 + payload.len()) as u16).to_be_bytes());
    b[42..].copy_from_slice(payload);
    b
}
fn payload(frame: &[u8]) -> Option<&[u8]> {
    if frame.len() < 42
        || frame[12..14] != [8, 0]
        || frame[14] >> 4 != 4
        || frame[23] != 17
        || frame[26..30] != PEER
        || frame[30..34] != LOCAL
    {
        return None;
    }
    let h = 4 * (frame[14] & 15) as usize;
    if h < 20 {
        return None;
    }
    let d = frame.get(14 + h..)?;
    if d.len() < 8 || d[..2] != 9003u16.to_be_bytes() || d[2..4] != 12346u16.to_be_bytes() {
        return None;
    }
    d.get(8..u16::from_be_bytes([d[4], d[5]]) as usize)
}
pub(super) fn receive(service: u32, sink: &mut impl Write, stop: &AtomicBool) -> io::Result<()> {
    let mut dev = Device::open(service)?;
    let host = dev.initialize()?;
    let mut remote = None;
    let mut video = dji::Video::new(RandomState::new().hash_one(service) as u16);
    let handshake = video.handshake();
    let mut started = false;
    let mut b = [0; 16384];
    let begin = Instant::now();
    let mut next = begin;
    while !stop.load(Ordering::Acquire) {
        if begin.elapsed() > Duration::from_secs(3) && remote.is_none() {
            return Err(invalid("DJI USB ARP timeout"));
        }
        if !started && Instant::now() >= next {
            if let Some(peer) = remote {
                dev.write(&udp(host, peer, &handshake))?;
            } else {
                dev.write(&arp(host, None))?;
            }
            next = Instant::now() + Duration::from_millis(250);
        }
        let mut data = dev.read(&mut b)?;
        while data.len() >= 44 && le(data, 0) == 1 {
            let end = le(data, 4) as usize;
            let start = 8 + le(data, 8) as usize;
            let size = le(data, 12) as usize;
            if start < 44 || end > data.len() || start + size > end {
                break;
            }
            let frame = &data[start..start + size];
            data = &data[end..];
            if frame.len() >= 42
                && frame[12..14] == [8, 6]
                && frame[28..32] == PEER
                && frame[38..42] == LOCAL
            {
                let peer = frame[22..28].try_into().unwrap();
                if remote.is_none() || remote == Some(peer) && frame[21] == 1 {
                    remote = Some(peer);
                    dev.write(&arp(host, remote))?;
                    sleep(Duration::from_millis(20));
                    dev.write(&udp(host, peer, &handshake))?;
                    next = Instant::now() + Duration::from_millis(250);
                }
            } else if let (Some(peer), Some(message)) = (remote, payload(frame)) {
                started |= video.accept(message, sink, |ack| dev.write(&udp(host, peer, ack)))?;
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arp_udp_wire_format() {
        let host = [1, 2, 3, 4, 5, 6];
        let peer = [7, 8, 9, 10, 11, 12];
        assert_eq!(arp(host, None)[..6], [255; 6]);
        assert_eq!(arp(host, Some(peer))[32..38], peer);
        let mut msg = udp(host, peer, &[0x80, 0x81, 0x82]);
        assert_eq!(&msg[34..40], &[0x30, 0x3a, 0x23, 0x2b, 0, 11]);
        assert!(payload(&msg).is_none());
        msg[26..30].copy_from_slice(&PEER);
        msg[30..34].copy_from_slice(&LOCAL);
        msg[34..38].copy_from_slice(&[0x23, 0x2b, 0x30, 0x3a]);
        assert_eq!(payload(&msg).unwrap(), [0x80, 0x81, 0x82]);
        for i in 0..msg.len() {
            assert!(payload(&msg[..i]).is_none())
        }
    }
}
