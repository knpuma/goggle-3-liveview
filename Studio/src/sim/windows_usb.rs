// Windows sends directly from the SimView encoder to a single USB receiver.
// No desktop companion, browser, firmware write or installation on the host.
use super::{Fault, Stats};
use eyepiece_link::{Link, LinkOptions, LinkTransport, control, proto::*};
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
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum Phase {
    #[default]
    Detect,
    Interface,
    Adb,
    Receiver,
    Launch,
    Negotiate,
}

impl Phase {
    pub fn label(self, es: bool) -> &'static str {
        let l = |a, b| super::t(es, a, b);
        match self {
            Self::Detect => l(
                "Buscando Goggles 3 por USB…",
                "Looking for Goggles 3 over USB…",
            ),
            Self::Interface => l(
                "Esperando la interfaz USB de las gafas…",
                "Waiting for the goggles’ USB interface…",
            ),
            Self::Adb => l(
                "Comprobando la conexión ADB…",
                "Checking the ADB connection…",
            ),
            Self::Receiver => l(
                "Esperando al receptor de vídeo…",
                "Waiting for the video receiver…",
            ),
            Self::Launch => l("Iniciando el receptor…", "Starting the receiver…"),
            Self::Negotiate => l(
                "Comprobando el formato de vídeo…",
                "Checking the video format…",
            ),
        }
    }
}

// Bound discovery to the headset selected by the first USB scan. If Windows
// enumerates it again, it must still be on the same port with the same serial.
#[derive(PartialEq, Debug)]
struct Headset {
    bus: String,
    ports: Vec<u8>,
    serial: Option<String>,
}

fn bind_device(bound: &mut Option<Headset>, device: Headset) -> Result<(), Fault> {
    if let Some(first) = bound {
        if first.bus != device.bus
            || first.ports != device.ports
            || (first.serial.is_some() && first.serial != device.serial)
        {
            return Err(Fault::Changed);
        }
        if first.serial.is_none() {
            first.serial = device.serial;
        }
    } else {
        *bound = Some(device);
    }
    Ok(())
}

// The USB interface and the video receiver can become ready seconds apart.
fn wait_until<T>(
    stop: &AtomicBool,
    deadline: Instant,
    interval: Duration,
    mut step: impl FnMut() -> Result<T, Fault>,
) -> Result<T, Fault> {
    let mut last = Fault::Missing;
    loop {
        if stop.load(Ordering::Acquire) || Instant::now() >= deadline {
            return Err(last);
        }
        match step() {
            Err(e @ (Fault::Missing | Fault::Interface | Fault::Starting)) => last = e,
            result => return result,
        }
        let next = deadline.min(Instant::now() + interval);
        while let Some(left) = next.checked_duration_since(Instant::now()) {
            if stop.load(Ordering::Acquire) {
                return Err(last);
            }
            thread::sleep(left.min(Duration::from_millis(25)));
        }
    }
}

fn running(apps: &[control::pb::App]) -> Result<bool, Fault> {
    match apps.iter().find(|app| app.entry == control::BRIDGE_ENTRY) {
        Some(app) if app.pid != 0 && !app.ready => Err(Fault::Starting),
        Some(app) => Ok(app.pid != 0),
        // Older versions have no app list. Request the standard launch.
        None => Ok(false),
    }
}

impl Output {
    pub fn open(stats: Arc<Mutex<Stats>>, stop: &AtomicBool) -> Result<Self, Fault> {
        let mut bound = None;
        let deadline = Instant::now() + Duration::from_secs(18);
        let mut adb_wait = None;
        wait_until(stop, deadline, Duration::from_millis(500), || {
            let mut devices = nusb::list_devices()
                .wait()
                .map_err(|_| Fault::Usb)?
                .filter(|d| d.vendor_id() == 0x2ca3 && d.product_id() == 0x0020);
            let Some(device) = devices.next() else {
                stats.lock().unwrap().phase = Phase::Detect;
                return Err(Fault::Missing);
            };
            if devices.next().is_some() {
                return Err(Fault::Multiple);
            }
            let serial = device.serial_number().map(str::to_owned);
            bind_device(
                &mut bound,
                Headset {
                    bus: device.bus_id().to_owned(),
                    ports: device.port_chain().to_vec(),
                    serial: serial.clone(),
                },
            )?;
            let has = |sub| {
                device
                    .interfaces()
                    .any(|i| (i.class(), i.subclass(), i.protocol()) == (0xff, sub, 1))
            };
            if has(0x54) {
                stats.lock().unwrap().phase = Phase::Receiver;
                // Keep the upstream control connection alive until its stream is open.
                let controller = control::shared(serial.as_deref()).map_err(|_| Fault::Receiver)?;
                let status = controller.status().map_err(|_| Fault::Receiver)?;
                let active = running(&status.apps)?;
                if stop.load(Ordering::Acquire) {
                    return Err(Fault::Usb);
                }
                stats.lock().unwrap().phase = if active {
                    Phase::Negotiate
                } else {
                    Phase::Launch
                };
                let options = LinkOptions {
                    addr: String::new(),
                    transport: LinkTransport::Usb {
                        serial,
                        launch: (!active).then(|| vec!["-1".into()]),
                    },
                    connect_timeout: Duration::from_secs(3),
                    opentrack: None,
                    print_pose: false,
                    head_tracking: false,
                };
                return Display::start(options, stats.clone(), stop).map(Self::Display);
            }
            if has(0x42) {
                stats.lock().unwrap().phase = Phase::Adb;
                let start = *adb_wait.get_or_insert_with(Instant::now);
                if start.elapsed() >= Duration::from_secs(16) {
                    return Err(Fault::Receiver);
                }
                return match adb::Receiver::open(device, stats.clone()) {
                    Err(Fault::Starting) => {
                        stats.lock().unwrap().phase = Phase::Receiver;
                        Err(Fault::Starting)
                    }
                    res => res.map(Self::Legacy),
                };
            }
            stats.lock().unwrap().phase = Phase::Interface;
            Err(Fault::Interface)
        })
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
    owns_receiver: bool,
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
        stats.lock().unwrap().phase = Phase::Negotiate;
        let this = Self {
            owns_receiver: matches!(
                options.transport,
                LinkTransport::Usb {
                    launch: Some(_),
                    ..
                }
            ),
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
        if self.owns_receiver && self.link.alive() {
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
    fn one_press_survives_late_usb_and_receiver_start() {
        let stop = AtomicBool::new(false);
        let mut calls = 0;
        let result = wait_until(
            &stop,
            Instant::now() + Duration::from_secs(1),
            Duration::ZERO,
            || {
                calls += 1;
                match calls {
                    1 => Err(Fault::Missing),
                    2 => Err(Fault::Interface),
                    3 => Err(Fault::Starting),
                    _ => Ok(42),
                }
            },
        );
        assert_eq!(result, Ok(42));
        assert_eq!(calls, 4);
    }

    #[test]
    fn no_retries_on_refusal_replacement_or_cancel() {
        let stop = AtomicBool::new(false);
        for fault in [
            Fault::Authorization,
            Fault::Multiple,
            Fault::Changed,
            Fault::Receiver,
        ] {
            let mut tries = 0;
            let result: Result<(), Fault> = wait_until(
                &stop,
                Instant::now() + Duration::from_secs(1),
                Duration::ZERO,
                || {
                    tries += 1;
                    Err(fault)
                },
            );
            assert_eq!(result, Err(fault));
            assert_eq!(tries, 1);
        }
        let make = |port, serial: &str| Headset {
            bus: "1".into(),
            ports: vec![port],
            serial: Some(serial.into()),
        };
        let mut bound = None;
        assert!(bind_device(&mut bound, make(3, "abc")).is_ok());
        assert_eq!(bind_device(&mut bound, make(3, "xyz")), Err(Fault::Changed));
        assert_eq!(bind_device(&mut bound, make(4, "abc")), Err(Fault::Changed));
        stop.store(true, Ordering::Release);
        let cancelled: Result<(), Fault> = wait_until(
            &stop,
            Instant::now() + Duration::from_secs(1),
            Duration::ZERO,
            || panic!("cancelled"),
        );
        assert!(cancelled.is_err());
    }

    #[test]
    fn reuse_ready_receiver_and_wait_for_startup() {
        let app = |pid, ready| control::pb::App {
            entry: control::BRIDGE_ENTRY.into(),
            pid,
            ready,
            ..Default::default()
        };
        assert_eq!(running(&[app(0, false)]), Ok(false));
        assert_eq!(running(&[app(2, false)]), Err(Fault::Starting));
        assert_eq!(running(&[app(2, true)]), Ok(true));
    }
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
