// Windows sends directly from the SimView encoder to a single USB receiver.
// No desktop companion, browser, firmware write or installation on the host.
use super::{Fault, Stats};
use eyepiece_link::{Link, LinkOptions, LinkTransport, proto::*};
use nusb::MaybeFuture;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[path = "usb_adb.rs"]
mod adb;

pub(super) enum Output {
    Display(Display),
    Legacy(adb::Receiver),
}
impl Output {
    pub fn open(stats: Arc<Mutex<Stats>>, stop: &AtomicBool) -> Result<Self, Fault> {
        let mut devices = nusb::list_devices()
            .wait()
            .map_err(|_| Fault::Usb)?
            .filter(|d| d.vendor_id() == 0x2ca3 && d.product_id() == 0x0020);
        let device = devices.next().ok_or(Fault::Usb)?;
        if devices.next().is_some() {
            return Err(Fault::Multiple);
        }
        let has = |sub| {
            device
                .interfaces()
                .any(|i| (i.class(), i.subclass(), i.protocol()) == (0xff, sub, 1))
        };
        if has(0x54) {
            let options = LinkOptions {
                addr: String::new(),
                transport: LinkTransport::Usb {
                    serial: device.serial_number().map(str::to_owned),
                    launch: Some(vec!["-1".into()]),
                },
                connect_timeout: Duration::from_secs(3),
                opentrack: None,
                print_pose: false,
                head_tracking: false,
            };
            return Display::start(options, stats, stop).map(Self::Display);
        }
        if has(0x42) {
            return adb::Receiver::open(device, stats).map(Self::Legacy);
        }
        Err(Fault::Receiver)
    }

    pub fn poll(&mut self) -> Result<(), Fault> {
        match self {
            Self::Display(display) => display.poll(),
            Self::Legacy(receiver) => receiver.poll(),
        }
    }

    pub fn frame(&mut self, data: &[u8], key: bool) -> Result<(), Fault> {
        match self {
            Self::Display(display) => display.frame(data, key),
            Self::Legacy(receiver) => receiver.frame(data, key),
        }
    }
}

pub(super) struct Display {
    link: Arc<Link>,
    stats: Arc<Mutex<Stats>>,
    pending: std::collections::VecDeque<u64>,
}
impl Display {
    fn start(
        options: LinkOptions,
        stats: Arc<Mutex<Stats>>,
        stop: &AtomicBool,
    ) -> Result<Self, Fault> {
        let link = Link::connect(&options, Arc::new(|_| {})).map_err(|_| Fault::Receiver)?;
        let this = Self {
            link,
            stats,
            pending: Default::default(),
        };
        let start = Instant::now();
        loop {
            if stop.load(Ordering::Acquire)
                || !this.link.alive()
                || start.elapsed() > Duration::from_secs(3)
            {
                return Err(Fault::Receiver);
            }
            if let Some(info) = this.link.info() {
                if (info.fb_w, info.fb_h) != (1920, 1080) {
                    return Err(Fault::Receiver);
                }
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let config = StreamConfig {
            codec: EP_CODEC_H264,
            layout: EP_LAYOUT_MONO,
            pane: None,
        };
        this.link
            .configure(config, Duration::from_secs(3))
            .map_err(|_| Fault::Receiver)?;
        this.stats.lock().unwrap().connected = true;
        Ok(this)
    }
    fn frame(&mut self, data: &[u8], key: bool) -> Result<(), Fault> {
        let pts = eyepiece_link::clock::mono_us();
        self.link
            .send_video(pts, EP_CODEC_H264, key, data)
            .map_err(|_| Fault::Usb)?;
        if self.pending.len() >= 512 {
            self.pending.pop_front();
        }
        self.pending.push_back(pts);
        self.stats.lock().unwrap().sent(data.len());
        Ok(())
    }
    fn poll(&mut self) -> Result<(), Fault> {
        let mut report = self.link.shared.stats.lock().unwrap();
        if report.shown > 0 {
            let mut stats = self.stats.lock().unwrap();
            for &(pts, received, shown) in &report.display_times {
                if let Some(pos) = self.pending.iter().position(|&t| t == pts) {
                    self.pending.remove(pos);
                    if shown >= received && shown > 0 && shown - received < 4_000_000 {
                        stats.received += 1;
                        stats.ms = (shown - received) as f32 / 1000.;
                        stats.last = Some(Instant::now());
                        stats.dropped = report.dropped;
                    }
                }
            }
            report.reset_keep_totals();
        }
        if !self.link.alive() {
            return Err(Fault::Usb);
        }
        Ok(())
    }
}
impl Drop for Display {
    fn drop(&mut self) {
        if self.link.alive() {
            let _ = self.link.quit_bridge();
        }
        self.link.close();
        self.stats.lock().unwrap().connected = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    use wire::envelope::Message;
    #[test]
    fn display_negotiates_and_checks_every_receipt() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let options = LinkOptions {
            addr: listener.local_addr().unwrap().to_string(),
            transport: LinkTransport::Tcp,
            connect_timeout: Duration::from_secs(2),
            opentrack: None,
            print_pose: false,
            head_tracking: false,
        };
        let server = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            sock.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
            let info = wire::Info {
                version: EP_VERSION,
                framebuffer_width: 1920,
                framebuffer_height: 1080,
                ..Default::default()
            };
            sock.write_all(&bridge_frame(Message::Info(info)).unwrap())
                .unwrap();
            let mut video = vec![];
            let mut configured = false;
            let mut count = 0;
            loop {
                let mut h = [0; 4];
                if sock.read_exact(&mut h).is_err() {
                    break;
                }
                let mut data = vec![0; u32::from_be_bytes(h) as usize];
                sock.read_exact(&mut data).unwrap();
                let env = decode_envelope(&data, EP_MAX_PAYLOAD as usize).unwrap();
                match env.message.unwrap() {
                    Message::Configure(_) => {
                        let ack = wire::Envelope {
                            id: env.id,
                            message: Some(Message::ConfigureAck(wire::Acknowledgement {
                                status: 0,
                            })),
                            ..Default::default()
                        };
                        sock.write_all(&encode_frame(&ack, EP_MAX_PAYLOAD as usize).unwrap())
                            .unwrap();
                        configured = true;
                    }
                    Message::Video(v) => {
                        assert!(configured);
                        assert_eq!(&v.access_unit[..5], &[0, 0, 1, 9, 240]);
                        video.extend_from_slice(&v.access_unit);
                        let receipt = bridge_frame(Message::Frame(wire::Frame {
                            pts_us: v.pts_us,
                            received_us: 1000,
                            shown_us: 5500,
                            ..Default::default()
                        }))
                        .unwrap();
                        sock.write_all(&receipt).unwrap();
                        sock.write_all(&receipt).unwrap();
                        count += 1;
                    }
                    _ => {}
                }
            }
            assert_eq!(count, 60);
            if let Some(path) = std::env::var_os("FPV_SIM_TEST_WIRE_V4") {
                std::fs::write(path, video).unwrap();
            }
        });
        let stats = Arc::new(Mutex::new(Stats::default()));
        let mut session = Display::start(options, stats.clone(), &AtomicBool::new(false)).unwrap();
        use crate::sim::codec;
        let mut encoder = codec::Encoder::new(100, 40_000_000).unwrap();
        let mut raw = vec![];
        let mut data = vec![];
        let mut sent = 0;
        let mut next = 0;
        let deadline = Instant::now() + Duration::from_secs(8);
        while sent < 60 && Instant::now() < deadline {
            let frame = codec::Surface::pattern(next).unwrap();
            if encoder.submit(&frame, 10000 * next as i64).unwrap() {
                next += 1;
            }
            while let Some(sample) = encoder.next().unwrap() {
                let key = codec::unit(&sample, &mut raw, &mut data).unwrap();
                session.frame(&data, key).unwrap();
                sent += 1;
                if sent == 60 {
                    break;
                }
            }
            session.poll().unwrap();
            thread::sleep(Duration::from_millis(4));
        }
        assert_eq!(sent, 60);
        for _ in 0..200 {
            session.poll().unwrap();
            if stats.lock().unwrap().received == 60 {
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        drop(session);
        server.join().unwrap();
        let s = stats.lock().unwrap();
        assert_eq!(
            (s.sent, s.received, s.ms, s.connected),
            (60, 60, 4.5, false)
        );
    }
}
