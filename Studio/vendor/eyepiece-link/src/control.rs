//! tinkerglass' control protocol on one of the goggles' link interfaces (see [`crate::usb`]): the
//! status, the mods' settings and their mod.json, launching PC Display's bridge, events, and byte
//! streams to a mod on the same connection ([`LinkStream`]). The server is tinkerglass' core.link;
//! the schema is a copy of tinkerglass' `contract/tinkerglass-control.proto` (`contract/` here;
//! `tests/control_schema.rs` checks it against a tinkerglass checkout). tinkerglass'
//! `host/core/src/link.ts` is the reference client; this one does the same on the wire.
//!
//! A client holds one connection (one link interface) and opens all its streams on it: the
//! goggles monitor and the PC Display session share [`shared`]'s.
//!
//! Framing: one frame per USB transfer, `'T' | version 1 | channel | 0 | u32le length | payload`,
//! ended by a zero-length packet when its size is a multiple of the packet size. Channel 0 carries
//! the protobuf messages (at most 16 KiB), channels 1-255 the streams' bytes (at most 64 KiB per
//! frame). One frame is in flight at a time; waiting stream frames go before control frames, and a
//! waiting control frame goes after at most 16 stream frames.

use crate::usb::{self, UsbDevice};
use nusb::io::{EndpointRead, EndpointWrite};
use nusb::transfer::{Bulk, In, Out};
use prost::Message;
use std::collections::{HashMap, VecDeque};
use std::io::{ErrorKind, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

// prost's code: Response.status (with tgd's status) is larger than the other answers
#[allow(clippy::large_enum_variant)]
pub mod pb {
    include!(concat!(env!("OUT_DIR"), "/tinkerglass.control.v1.rs"));
}

pub const FRAME_MAGIC: u8 = b'T';
pub const FRAME_VERSION: u8 = 1;
pub const FRAME_HEADER: usize = 8;
/// tinkerglass `contract/device.json` `limits.link_payload_max`: a control message
pub const PAYLOAD_MAX: usize = 16384;
/// `limits.link_stream_chunk`: the most bytes of a stream in one frame
pub const STREAM_CHUNK: usize = 65536;
/// `limits.link_stream_recv_max`: a stream whose unread bytes outgrow this is closed
pub const STREAM_RECV_MAX: usize = 4 << 20;
/// The stream data a waiting control frame lets go first (16 full stream frames).
const CONTROL_WAIT_BYTES: usize = 16 * STREAM_CHUNK;
/// What a read of one transfer asks for: a whole stream frame, rounded up to bulk packets, and one more.
const RECV_MAX: usize = (FRAME_HEADER + STREAM_CHUNK).div_ceil(512) * 512 + 512;
/// The read timeout of the reader thread (how soon it sees a close).
const POLL: Duration = Duration::from_millis(100);
/// A request's answer (`TIMEOUTS.read` in link.ts).
const READ_TIMEOUT: Duration = Duration::from_secs(8);
/// A USB write that does not complete in this time ends the connection.
const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
/// The Hello's answer.
const HELLO_TIMEOUT: Duration = Duration::from_secs(2);
/// Events nobody reads are dropped beyond this.
const EVENTS_MAX: usize = 64;
/// PC Display's mod id: its first app entry is the bridge, and its stream service has this name.
pub const BRIDGE_ENTRY: &str = "pcdisplay";

/// A frame of `channel` (0: a control message, 1-255: a stream's bytes).
pub fn frame_bytes(channel: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(FRAME_HEADER + payload.len());
    out.extend_from_slice(&[FRAME_MAGIC, FRAME_VERSION, channel, 0]);
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// `message` as one control frame.
pub fn frame(message: &pb::ClientMessage) -> Vec<u8> {
    frame_bytes(0, &message.encode_to_vec())
}

/// Joins transfers into frames; drops what is not a frame (another version, byte 3 not 0, too
/// long for its channel).
#[derive(Default)]
pub struct FrameReader {
    buf: Vec<u8>,
}

impl FrameReader {
    /// The whole frames so far, as (channel, payload).
    pub fn push(&mut self, data: &[u8]) -> Vec<(u8, Vec<u8>)> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        let mut at = 0;
        loop {
            let b = &self.buf[at..];
            if !b.is_empty() && b[0] != FRAME_MAGIC {
                at = self.buf.len();
                break;
            }
            if b.len() < FRAME_HEADER {
                break;
            }
            let channel = b[2];
            let len = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
            let max = if channel == 0 { PAYLOAD_MAX } else { STREAM_CHUNK };
            if b[1] != FRAME_VERSION || b[3] != 0 || len > max {
                at = self.buf.len();
                break;
            }
            if b.len() < FRAME_HEADER + len {
                break;
            }
            out.push((channel, b[FRAME_HEADER..FRAME_HEADER + len].to_vec()));
            at += FRAME_HEADER + len;
        }
        self.buf.drain(..at);
        out
    }
}

/// A Launch that did not start the app, with the server's code.
#[derive(Debug)]
pub struct LaunchError {
    pub code: pb::Code,
    pub message: String,
}

/// A frame waiting for the writer; `done` hears how its write went.
struct Outgoing {
    channel: u8,
    bytes: Vec<u8>,
    done: Option<Sender<Result<(), String>>>,
}

#[derive(Default)]
struct OutQueues {
    stream: VecDeque<Outgoing>,
    control: VecDeque<Outgoing>,
    /// stream bytes sent while a control frame waited
    passed: usize,
}

impl OutQueues {
    /// The next frame to write, as link.ts' `flush` picks it.
    fn next(&mut self) -> Option<Outgoing> {
        let control = !self.control.is_empty() && (self.stream.is_empty() || self.passed >= CONTROL_WAIT_BYTES);
        let next = if control { self.control.pop_front() } else { self.stream.pop_front() }?;
        if control {
            self.passed = 0;
        } else if !self.control.is_empty() {
            self.passed += next.bytes.len();
        }
        Some(next)
    }
}

/// What a stream received and whether it ended.
#[derive(Default)]
struct StreamBuf {
    chunks: VecDeque<Vec<u8>>,
    queued: usize,
    ended: Option<String>,
}

#[derive(Default)]
struct StreamState {
    buf: Mutex<StreamBuf>,
    cv: Condvar,
}

impl StreamState {
    fn lock(&self) -> MutexGuard<'_, StreamBuf> {
        self.buf.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A frame arrived; false: the unread queue would outgrow the limit (nothing is kept).
    fn data(&self, bytes: Vec<u8>) -> bool {
        let mut b = self.lock();
        if b.ended.is_some() {
            return true;
        }
        if b.queued + bytes.len() > STREAM_RECV_MAX {
            b.chunks.clear();
            b.queued = 0;
            return false;
        }
        b.queued += bytes.len();
        b.chunks.push_back(bytes);
        self.cv.notify_all();
        true
    }

    fn end(&self, why: &str) {
        let mut b = self.lock();
        if b.ended.is_none() {
            b.ended = Some(why.into());
        }
        self.cv.notify_all();
    }

    fn ended(&self) -> Option<String> {
        self.lock().ended.clone()
    }
}

/// The state the reader and writer threads share with the handles.
struct Inner {
    out: Mutex<OutQueues>,
    out_cv: Condvar,
    pending: Mutex<HashMap<u32, Sender<pb::Response>>>,
    events: Mutex<VecDeque<pb::Event>>,
    events_cv: Condvar,
    streams: Mutex<HashMap<u8, Arc<StreamState>>>,
    /// streams whose StreamOpened was handed to a request that has not picked them up yet
    opening: Mutex<HashMap<u8, Arc<StreamState>>>,
    welcome: Mutex<Option<pb::Welcome>>,
    welcome_cv: Condvar,
    /// set once the connection failed (the goggles went away, or the session ended)
    lost: Mutex<Option<String>>,
    stop: AtomicBool,
    next_id: AtomicU32,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Inner {
    fn new() -> Inner {
        Inner {
            out: Mutex::default(),
            out_cv: Condvar::new(),
            pending: Mutex::default(),
            events: Mutex::default(),
            events_cv: Condvar::new(),
            streams: Mutex::default(),
            opening: Mutex::default(),
            welcome: Mutex::new(None),
            welcome_cv: Condvar::new(),
            lost: Mutex::new(None),
            stop: AtomicBool::new(false),
            next_id: AtomicU32::new(1),
        }
    }

    fn lost(&self) -> Option<String> {
        lock(&self.lost).clone()
    }

    /// Queue a frame; with `wait`, the receiver hears how its write went.
    fn queue(&self, channel: u8, bytes: Vec<u8>, wait: bool) -> Option<Receiver<Result<(), String>>> {
        let (tx, rx) = if wait {
            let (tx, rx) = mpsc::channel();
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let o = Outgoing { channel, bytes, done: tx };
        let mut q = lock(&self.out);
        if let Some(why) = self.lost() {
            if let Some(d) = o.done {
                let _ = d.send(Err(format!("the control link is gone: {why}")));
            }
        } else if channel == 0 {
            q.control.push_back(o);
        } else {
            q.stream.push_back(o);
        }
        self.out_cv.notify_all();
        rx
    }

    fn send_control(&self, body: pb::client_message::Body) -> Result<(), String> {
        let rx = self.queue(0, frame(&pb::ClientMessage { body: Some(body) }), true).unwrap();
        rx.recv().unwrap_or_else(|_| Err("the control link is gone".into()))
    }

    /// Send a request without waiting for its answer (it is dropped when it comes).
    fn fire(&self, body: pb::request::Body) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let m = pb::ClientMessage { body: Some(pb::client_message::Body::Request(pb::Request { id, body: Some(body) })) };
        self.queue(0, frame(&m), false);
    }

    /// The stream ended: its reader hears why, its waiting frames fail.
    fn drop_stream(&self, channel: u8, why: &str) {
        let s = lock(&self.streams).remove(&channel);
        let o = lock(&self.opening).remove(&channel);
        for s in s.iter().chain(o.iter()) {
            s.end(why);
        }
        let mut q = lock(&self.out);
        let gone = format!("the stream ended: {why}");
        q.stream.retain_mut(|o| {
            if o.channel != channel {
                return true;
            }
            if let Some(d) = o.done.take() {
                let _ = d.send(Err(gone.clone()));
            }
            false
        });
    }

    /// A handle ends its own stream: the channel's entries go only if they are still this stream's
    /// (the goggles may have handed the channel to a newer stream since this one ended).
    fn drop_own_stream(&self, channel: u8, state: &Arc<StreamState>, why: &str) {
        let ours = |m: &Mutex<HashMap<u8, Arc<StreamState>>>| lock(m).get(&channel).is_some_and(|s| Arc::ptr_eq(s, state));
        if ours(&self.streams) || ours(&self.opening) {
            self.drop_stream(channel, why);
        } else {
            state.end(why);
        }
    }

    /// The connection is gone: requests in flight fail now, streams end, waiting frames fail.
    fn lose(&self, why: String) {
        {
            let mut lost = lock(&self.lost);
            if lost.is_some() {
                return;
            }
            *lost = Some(why.clone());
        }
        lock(&self.pending).clear();
        let streams: Vec<u8> = lock(&self.streams).keys().copied().collect();
        let gone = format!("the control link is gone: {why}");
        for ch in streams {
            self.drop_stream(ch, &gone);
        }
        for (_, s) in lock(&self.opening).drain() {
            s.end(&gone);
        }
        let waiting: Vec<Outgoing> = {
            let mut q = lock(&self.out);
            let q = &mut *q;
            q.stream.drain(..).chain(q.control.drain(..)).collect()
        };
        for o in waiting {
            if let Some(d) = o.done {
                let _ = d.send(Err(gone.clone()));
            }
        }
        self.out_cv.notify_all();
        self.events_cv.notify_all();
        self.welcome_cv.notify_all();
    }

    /// A control message from the goggles.
    fn handle(&self, m: pb::server_message::Body) {
        use pb::server_message::Body;
        let welcomed = lock(&self.welcome).is_some();
        match m {
            Body::Welcome(w) => {
                if !welcomed {
                    *lock(&self.welcome) = Some(w);
                    self.welcome_cv.notify_all();
                }
            }
            // anything before the Welcome was queued for an earlier client
            _ if !welcomed => {}
            Body::Response(r) => {
                // under the lock until the answer is handed over: a request that times out checks
                // for an answer that came late under the same lock (see `ControlLink::request`)
                let mut pending = lock(&self.pending);
                let done = pending.remove(&r.id);
                // the stream exists before its first frame can arrive; a StreamOpen nobody waits
                // for any more (its timeout) is closed again
                if let Some(pb::response::Body::StreamOpened(o)) = &r.body {
                    match u8::try_from(o.channel) {
                        Ok(ch) if ch != 0 && done.is_some() => {
                            let s = Arc::new(StreamState::default());
                            lock(&self.streams).insert(ch, s.clone());
                            lock(&self.opening).insert(ch, s);
                        }
                        _ => self.fire(pb::request::Body::StreamClose(pb::StreamClose { channel: o.channel })),
                    }
                }
                if let Some(done) = done {
                    let _ = done.send(r);
                }
                drop(pending);
            }
            Body::Event(e) => match e.body {
                Some(pb::event::Body::StreamClosed(c)) => {
                    if let Ok(ch) = u8::try_from(c.channel) {
                        let why = if c.reason.is_empty() { "the goggles ended the stream".into() } else { c.reason };
                        self.drop_stream(ch, &why);
                    }
                }
                // the server ends (the session stops or restarts): the next one knows nothing of
                // this client
                Some(pb::event::Body::Closing(c)) => {
                    let why = if c.reason.is_empty() { "the goggles closed the link".into() } else { c.reason };
                    self.lose(why);
                }
                Some(_) => {
                    let mut q = lock(&self.events);
                    if q.len() >= EVENTS_MAX {
                        q.pop_front();
                    }
                    q.push_back(e);
                    self.events_cv.notify_all();
                }
                None => {}
            },
        }
    }

    /// A frame from the goggles.
    fn frame(&self, channel: u8, payload: Vec<u8>) {
        if channel == 0 {
            if let Ok(pb::ServerMessage { body: Some(body) }) = pb::ServerMessage::decode(&payload[..]) {
                self.handle(body);
            }
            return;
        }
        let s = lock(&self.streams).get(&channel).cloned();
        if let Some(s) = s {
            if !s.data(payload) {
                self.drop_stream(channel, &format!("the stream queued over {} MiB unread", STREAM_RECV_MAX >> 20));
                self.fire(pb::request::Body::StreamClose(pb::StreamClose { channel: channel.into() }));
            }
        }
    }

    fn read_loop(&self, mut reader: impl Read) {
        let mut frames = FrameReader::default();
        let mut buf = vec![0u8; RECV_MAX];
        while !self.stop.load(Ordering::Relaxed) && self.lost().is_none() {
            match reader.read(&mut buf).map_err(usb::io_error) {
                Ok(0) => {}
                Ok(n) => {
                    for (channel, payload) in frames.push(&buf[..n]) {
                        self.frame(channel, payload);
                    }
                }
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::Interrupted) => {}
                Err(e) => {
                    self.lose(format!("USB read from the link interface failed: {e}"));
                    return;
                }
            }
        }
        self.lose("closed".into());
    }

    fn write_loop(&self, mut writer: impl FrameWrite) {
        loop {
            let next = {
                let mut q = lock(&self.out);
                loop {
                    if self.stop.load(Ordering::Relaxed) || self.lost().is_some() {
                        return;
                    }
                    if let Some(o) = q.next() {
                        break o;
                    }
                    q = self.out_cv.wait(q).unwrap_or_else(|e| e.into_inner());
                }
            };
            let r = writer.write_frame(&next.bytes).map_err(usb::io_error).map_err(|e| format!("USB write to the link interface failed: {e}"));
            if let Some(d) = next.done {
                let _ = d.send(r.clone());
            }
            if let Err(e) = r {
                self.lose(e);
                return;
            }
        }
    }
}

/// One frame per transfer (a USB endpoint, or a test's pipe).
trait FrameWrite {
    fn write_frame(&mut self, bytes: &[u8]) -> std::io::Result<()>;
}

impl FrameWrite for EndpointWrite<Bulk> {
    fn write_frame(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.write_all(bytes)?;
        self.flush_end()?;
        Ok(())
    }
}

/// The control link on one link interface, after Hello/Welcome. Requests may come from several
/// threads at once; a reader thread hands answers to their requests, events to [`Self::poll_event`]
/// and stream frames to their stream.
pub struct ControlLink {
    inner: Arc<Inner>,
    threads: Mutex<Vec<JoinHandle<()>>>,
    usb: Mutex<Option<UsbDevice>>,
    pub welcome: pb::Welcome,
    /// the claimed interface's number
    pub interface: u8,
    /// the goggles' USB serial number (None: unknown, or not over USB)
    pub serial: Option<String>,
}

/// The process's connection, while anyone holds it: the goggles monitor and the PC Display
/// session use the same one (a client holds one connection, the other link interface is for a
/// second client such as the tinkerglass web app).
static SHARED: Mutex<Weak<ControlLink>> = Mutex::new(Weak::new());

/// The process's connection to the goggles: the one that is open, else a new one.
pub fn shared(serial: Option<&str>) -> Result<Arc<ControlLink>, String> {
    let mut s = lock(&SHARED);
    if let Some(link) = s.upgrade() {
        if link.alive() {
            // never another pair of goggles than the one asked for
            if let (Some(want), Some(have)) = (serial, link.serial.as_deref()) {
                if want != have {
                    return Err(format!(
                        "already connected to the goggles with USB serial {have}: stop the session and close the \
                         Goggles page's connection before selecting {want}"
                    ));
                }
            }
            return Ok(link);
        }
        // a lost connection that someone still holds keeps its interface claimed: let it go, so
        // the new one gets the same interface (not the one the web app uses)
        link.close();
    }
    let link = Arc::new(ControlLink::open(serial, CLIENT)?);
    *s = Arc::downgrade(&link);
    Ok(link)
}

impl ControlLink {
    /// Claim a free link interface (the highest first, so the tinkerglass web app keeps the
    /// first) and say Hello. `client` is our name and version, for the goggles' log.
    pub fn open(serial: Option<&str>, client: &str) -> Result<ControlLink, String> {
        let usb = usb::open_link(serial)?;
        let e = usb.endpoints;
        let in_ep = usb
            .interface
            .endpoint::<Bulk, In>(e.in_address)
            .map_err(|err| format!("cannot open the link interface's IN endpoint ({err})"))?;
        let out_ep = usb
            .interface
            .endpoint::<Bulk, Out>(e.out_address)
            .map_err(|err| format!("cannot open the link interface's OUT endpoint ({err})"))?;
        let reader = EndpointRead::new(in_ep, RECV_MAX).with_num_transfers(4).with_read_timeout(POLL);
        let writer = EndpointWrite::new(out_ep, FRAME_HEADER + STREAM_CHUNK).with_write_timeout(WRITE_TIMEOUT);
        let interface = e.interface_number;
        let mut link = ControlLink::start(reader, writer, interface);
        link.serial = usb.serial.clone();
        *lock(&link.usb) = Some(usb);
        link.hello(client)
    }

    /// The threads over a transport, before the Hello.
    fn start(reader: impl Read + Send + 'static, writer: impl FrameWrite + Send + 'static, interface: u8) -> ControlLink {
        let inner = Arc::new(Inner::new());
        let r = inner.clone();
        let w = inner.clone();
        let threads = vec![
            std::thread::Builder::new().name("tg-link-rx".into()).spawn(move || r.read_loop(reader)).unwrap(),
            std::thread::Builder::new().name("tg-link-tx".into()).spawn(move || w.write_loop(writer)).unwrap(),
        ];
        ControlLink { inner, threads: Mutex::new(threads), usb: Mutex::new(None), welcome: pb::Welcome::default(), interface, serial: None }
    }

    /// Hello → Welcome, and the protocol check (the versions match exactly).
    fn hello(mut self, client: &str) -> Result<ControlLink, String> {
        let deadline = Instant::now() + HELLO_TIMEOUT;
        let hello = pb::client_message::Body::Hello(pb::Hello {
            role: pb::Role::PcApp as i32,
            protocol: PROTOCOL as u32,
            client: client.into(),
        });
        // the write is inside the timeout too: with nothing serving the interface it never completes
        let sent = self.inner.queue(0, frame(&pb::ClientMessage { body: Some(hello) }), true).unwrap();
        match sent.recv_timeout(HELLO_TIMEOUT) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(no_session(&e)),
            Err(_) => {
                return Err(no_session(
                    "the USB write never completed: the mods are not running, or the USB connection is stuck",
                ))
            }
        }
        let mut w = lock(&self.inner.welcome);
        while w.is_none() && self.inner.lost().is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            w = self.inner.welcome_cv.wait_timeout(w, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        let Some(welcome) = w.clone() else {
            drop(w);
            let why = self.inner.lost().unwrap_or_else(|| "it took the hello but did not answer".into());
            return Err(no_session(&why));
        };
        drop(w);
        check_protocol(&welcome)?;
        self.welcome = welcome;
        Ok(self)
    }

    /// Does the connection still work?
    pub fn alive(&self) -> bool {
        self.inner.lost().is_none()
    }

    fn request(&self, body: pb::request::Body, timeout: Duration, what: &str) -> Result<pb::Response, String> {
        if let Some(why) = self.inner.lost() {
            return Err(format!("{what}: the control link is gone: {why}"));
        }
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        lock(&self.inner.pending).insert(id, tx);
        let m = pb::ClientMessage { body: Some(pb::client_message::Body::Request(pb::Request { id, body: Some(body) })) };
        let sent = self.inner.queue(0, frame(&m), true).unwrap();
        let deadline = Instant::now() + timeout;
        let result = match sent.recv_timeout(timeout) {
            Ok(Ok(())) => match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(r) => Ok(r),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    Err(format!("{what}: the goggles did not answer the request in time ({} s)", timeout.as_secs()))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => Err(format!(
                    "{what}: the control link is gone: {}",
                    self.inner.lost().unwrap_or_default()
                )),
            },
            Ok(Err(e)) => Err(format!("{what}: {e}")),
            Err(_) => Err(format!("{what}: the USB write did not complete")),
        };
        // an answer that came after the timeout: a stream it opened would wait for a reader forever
        let late = {
            let mut pending = lock(&self.inner.pending);
            pending.remove(&id);
            rx.try_recv().ok()
        };
        if result.is_err() {
            if let Some(pb::Response { body: Some(pb::response::Body::StreamOpened(o)), .. }) = late {
                if let Ok(ch) = u8::try_from(o.channel) {
                    self.inner.drop_stream(ch, "its request timed out");
                }
                self.inner.fire(pb::request::Body::StreamClose(pb::StreamClose { channel: o.channel }));
            }
        }
        result
    }

    /// A request that must succeed.
    fn ok(&self, body: pb::request::Body, what: &str) -> Result<pb::Response, String> {
        let r = self.request(body, READ_TIMEOUT, what)?;
        if r.code != pb::Code::Ok as i32 {
            return Err(if r.message.is_empty() { format!("{what} failed (code {})", r.code) } else { r.message });
        }
        Ok(r)
    }

    /// Hear of these topics from now on (replaces an earlier subscription).
    pub fn subscribe(&self, topics: &[pb::Topic]) -> Result<(), String> {
        self.inner.send_control(pb::client_message::Body::Subscribe(pb::Subscribe {
            topics: topics.iter().map(|t| *t as i32).collect(),
        }))
    }

    /// The next event of a subscribed topic, waiting at most `timeout`; an error once the link is gone.
    pub fn poll_event(&self, timeout: Duration) -> Result<Option<pb::Event>, String> {
        let deadline = Instant::now() + timeout;
        let mut q = lock(&self.inner.events);
        loop {
            if let Some(e) = q.pop_front() {
                return Ok(Some(e));
            }
            if let Some(why) = self.inner.lost() {
                return Err(why);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            q = self.inner.events_cv.wait_timeout(q, left).unwrap_or_else(|e| e.into_inner()).0;
        }
    }

    /// Every setting of a mod ("" = of every mod with settings), defaults filled in.
    pub fn get_config(&self, module: &str) -> Result<Vec<pb::ModConfig>, String> {
        match self.ok(pb::request::Body::GetConfig(pb::GetConfig { r#mod: module.into() }), "reading the settings")?.body {
            Some(pb::response::Body::Config(c)) => Ok(c.mods),
            _ => Ok(Vec::new()),
        }
    }

    /// An installed mod's mod.json as the install wrote it (compact JSON): its settings' labels,
    /// types, choices and ranges.
    pub fn get_manifest(&self, module: &str) -> Result<String, String> {
        let what = format!("reading the mod.json of {module}");
        match self.ok(pb::request::Body::GetManifest(pb::GetManifest { r#mod: module.into() }), &what)?.body {
            Some(pb::response::Body::Manifest(m)) => Ok(m.manifest),
            _ => Err(format!("{what}: no mod.json in the answer")),
        }
    }

    /// Change some settings of a mod (checked on the goggles); `apply` reloads the UI when one
    /// that is not live changed.
    pub fn set_config(&self, module: &str, values: &[(String, String)], apply: bool) -> Result<pb::ConfigSet, String> {
        let values = values.iter().map(|(k, v)| pb::Setting { key: k.clone(), value: v.clone() }).collect();
        match self.ok(pb::request::Body::SetConfig(pb::SetConfig { r#mod: module.into(), values, apply }), "saving the settings")?.body {
            Some(pb::response::Body::ConfigSet(c)) => Ok(c),
            _ => Ok(pb::ConfigSet::default()),
        }
    }

    /// Start an app as a tap in the goggles' menu does; with `ready_timeout_ms` the answer comes
    /// once it serves its clients.
    pub fn launch(&self, launch: pb::Launch) -> Result<Result<pb::Launched, LaunchError>, String> {
        let wait = Duration::from_millis(u64::from(launch.ready_timeout_ms)) + Duration::from_secs(6);
        let what = format!("launch {}", launch.entry);
        let r = self.request(pb::request::Body::Launch(launch), wait, &what)?;
        let code = pb::Code::try_from(r.code).unwrap_or(pb::Code::Failed);
        Ok(match code {
            pb::Code::Ok | pb::Code::AlreadyRunning => Ok(match r.body {
                Some(pb::response::Body::Launch(l)) => l,
                _ => pb::Launched::default(),
            }),
            _ => Err(LaunchError { code, message: r.message }),
        })
    }

    pub fn status(&self) -> Result<pb::Status, String> {
        let r = self.request(pb::request::Body::Status(pb::GetStatus {}), READ_TIMEOUT, "status")?;
        match r.body {
            Some(pb::response::Body::Status(s)) if r.code == pb::Code::Ok as i32 => Ok(s),
            _ => Err(format!("status failed: {}", r.message)),
        }
    }

    /// A byte stream to `service` (a mod id) on this connection; the mod must listen on its
    /// stream socket. `pid` (its Launch's): only that instance may answer (Code::NotFound otherwise).
    pub fn open_stream(self: &Arc<Self>, service: &str, pid: u32) -> Result<LinkStream, String> {
        let what = format!("opening a stream to {service}");
        let r = self.request(pb::request::Body::StreamOpen(pb::StreamOpen { service: service.into(), pid }), READ_TIMEOUT, &what)?;
        if r.code != pb::Code::Ok as i32 {
            let code = pb::Code::try_from(r.code).unwrap_or(pb::Code::Failed);
            return Err(StreamOpenError { code, message: r.message }.to_string());
        }
        let channel = match r.body {
            Some(pb::response::Body::StreamOpened(o)) => u8::try_from(o.channel).ok().filter(|c| *c != 0),
            _ => None,
        }
        .ok_or_else(|| format!("{what}: no channel in the answer"))?;
        let state = lock(&self.inner.opening)
            .remove(&channel)
            .ok_or_else(|| format!("{what}: no channel in the answer"))?;
        Ok(LinkStream { link: self.clone(), state, channel, closed: AtomicBool::new(false) })
    }

    /// Let go of the interface: the threads end, waiting requests and streams fail.
    pub fn close(&self) {
        self.inner.stop.store(true, Ordering::Relaxed);
        self.inner.out_cv.notify_all();
        self.inner.lose("closed".into());
        for t in lock(&self.threads).drain(..) {
            if t.thread().id() != std::thread::current().id() {
                let _ = t.join();
            }
        }
        lock(&self.usb).take();
    }
}

impl Drop for ControlLink {
    fn drop(&mut self) {
        self.close();
    }
}

/// A refused StreamOpen, said for people.
struct StreamOpenError {
    code: pb::Code,
    message: String,
}

impl std::fmt::Display for StreamOpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.code {
            pb::Code::NotFound => write!(
                f,
                "the bridge does not offer its stream ({}): PC Display 0.6.0 or newer streams over the link",
                self.message
            ),
            _ => write!(f, "opening the bridge's stream failed: {}", self.message),
        }
    }
}

/// A byte stream to a mod on its own channel of a connection: [`Self::write_parts`] cuts the bytes
/// into frames, [`StreamReader`] gives what the mod sent. It ends with [`Self::close`] (also on
/// drop), when the mod closes its end, and with the connection.
pub struct LinkStream {
    link: Arc<ControlLink>,
    state: Arc<StreamState>,
    pub channel: u8,
    closed: AtomicBool,
}

impl LinkStream {
    /// Send bytes (the parts one after the other) and wait until they are written.
    pub fn write_parts(&self, parts: &[&[u8]]) -> std::io::Result<()> {
        if let Some(why) = self.state.ended() {
            return Err(std::io::Error::new(ErrorKind::BrokenPipe, format!("the stream ended: {why}")));
        }
        let mut waits = Vec::new();
        for chunk in Chunks::new(parts, STREAM_CHUNK) {
            if let Some(rx) = self.link.inner.queue(self.channel, frame_bytes(self.channel, &chunk), true) {
                waits.push(rx);
            }
        }
        for rx in waits {
            match rx.recv() {
                Ok(Ok(())) => {}
                Ok(Err(e)) => return Err(std::io::Error::new(ErrorKind::BrokenPipe, e)),
                Err(_) => return Err(ErrorKind::BrokenPipe.into()),
            }
        }
        Ok(())
    }

    /// What reads the stream (one reader at a time).
    pub fn reader(&self) -> StreamReader {
        StreamReader { state: self.state.clone(), chunk: Vec::new(), at: 0, timeout: POLL }
    }

    /// Why the stream ended, if it did.
    pub fn ended(&self) -> Option<String> {
        self.state.ended()
    }

    /// The link interface it runs on.
    pub fn interface(&self) -> u8 {
        self.link.interface
    }

    /// End the stream: the goggles end the mod's side too (an error answer is a stream that ended
    /// already). Waits for the answer.
    pub fn close(&self) {
        if self.closed.swap(true, Ordering::Relaxed) {
            return;
        }
        let ended = self.state.ended().is_some();
        self.link.inner.drop_own_stream(self.channel, &self.state, "closed");
        if !ended && self.link.alive() {
            let _ = self.link.request(
                pb::request::Body::StreamClose(pb::StreamClose { channel: self.channel.into() }),
                READ_TIMEOUT,
                "closing a stream",
            );
        }
    }
}

impl Drop for LinkStream {
    /// Waits for the StreamClose's answer: a frame only queued would be thrown away when this held
    /// the last reference to the connection, which closes right after.
    fn drop(&mut self) {
        self.close();
    }
}

/// Reads a [`LinkStream`]: blocks up to its poll interval, then returns `TimedOut` (so a reader
/// loop can check whether it should go on); an error once the stream ended.
pub struct StreamReader {
    state: Arc<StreamState>,
    chunk: Vec<u8>,
    at: usize,
    timeout: Duration,
}

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.at >= self.chunk.len() {
            let mut b = self.state.lock();
            let deadline = Instant::now() + self.timeout;
            loop {
                if let Some(c) = b.chunks.pop_front() {
                    b.queued -= c.len();
                    self.chunk = c;
                    self.at = 0;
                    break;
                }
                if let Some(why) = &b.ended {
                    return Err(std::io::Error::new(ErrorKind::ConnectionAborted, format!("the stream ended: {why}")));
                }
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(ErrorKind::TimedOut.into());
                }
                b = self.state.cv.wait_timeout(b, left).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
        let n = buf.len().min(self.chunk.len() - self.at);
        buf[..n].copy_from_slice(&self.chunk[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// The parts' bytes in pieces of at most `size`.
struct Chunks<'a> {
    parts: &'a [&'a [u8]],
    part: usize,
    at: usize,
    size: usize,
}

impl<'a> Chunks<'a> {
    fn new(parts: &'a [&'a [u8]], size: usize) -> Self {
        Chunks { parts, part: 0, at: 0, size }
    }
}

impl Iterator for Chunks<'_> {
    type Item = Vec<u8>;
    fn next(&mut self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        while out.len() < self.size && self.part < self.parts.len() {
            let p = self.parts[self.part];
            let n = (self.size - out.len()).min(p.len() - self.at);
            out.extend_from_slice(&p[self.at..self.at + n]);
            self.at += n;
            if self.at == p.len() {
                self.part += 1;
                self.at = 0;
            }
        }
        (!out.is_empty()).then_some(out)
    }
}

/// The control protocol this program speaks (contract/tinkerglass-control.proto `Protocol`).
pub const PROTOCOL: pb::Protocol = pb::Protocol::V2;

/// The versions match exactly: goggles with an older protocol need a tinkerglass update (the
/// tinkerglass web app installs it over ADB), a newer one needs a newer pcdisplay.
fn check_protocol(w: &pb::Welcome) -> Result<(), String> {
    let version = if w.version.is_empty() { "?" } else { &w.version };
    let ours = PROTOCOL as u32;
    if w.protocol < ours {
        return Err(format!(
            "the goggles run tinkerglass {version} (control protocol {}); pcdisplay {} needs protocol {ours}: \
             update tinkerglass on the goggles first (with the tinkerglass web app)",
            w.protocol,
            env!("CARGO_PKG_VERSION")
        ));
    }
    if w.protocol > ours {
        return Err(format!(
            "the goggles run tinkerglass {version} (control protocol {}); pcdisplay {} speaks protocol {ours}: \
             update pcdisplay",
            w.protocol,
            env!("CARGO_PKG_VERSION")
        ));
    }
    Ok(())
}

fn no_session(why: &str) -> String {
    format!("the goggles do not answer on their link interface ({why}): are the tinkerglass mods running?")
}

/// Our name and version, for the goggles' log.
pub const CLIENT: &str = concat!("pcdisplay ", env!("CARGO_PKG_VERSION"));

/// Start PC Display's bridge for a PC session (`args`, e.g. `-1`) and wait until it listens on
/// its stream socket; its pid.
pub fn launch_bridge(link: &ControlLink, args: &[String], log: &dyn Fn(String)) -> Result<u32, String> {
    let launch = pb::Launch { entry: BRIDGE_ENTRY.into(), args: args.to_vec(), replace: true, ready_timeout_ms: 10_000 };
    let t0 = Instant::now();
    match link.launch(launch)? {
        Ok(l) => {
            log(format!(
                "bridge started on the goggles (pid {}, {} ms, tinkerglass {})",
                l.pid,
                t0.elapsed().as_millis(),
                link.welcome.version
            ));
            Ok(l.pid)
        }
        Err(e) => Err(match e.code {
            pb::Code::NotInstalled => "PC Display is not installed on the goggles: install tinkerglass with \
                                       its PC Display mod, then connect again"
                .into(),
            pb::Code::NoUi => "no tinkerglass session on the goggles: the goggles' menu did not take the \
                               start request (start the mods, then connect again)"
                .into(),
            _ => format!("the bridge did not start: {} (its log: `tg logs --bridge` in tinkerglass)", e.message),
        }),
    }
}

/// The bridge's stream for a PC session: launch it with `launch` (None: use the one that runs,
/// started from the goggles' menu), then open its stream (only the launched instance may answer).
pub fn bridge_stream(serial: Option<&str>, launch: Option<&[String]>, log: &dyn Fn(String)) -> Result<LinkStream, String> {
    let link = shared(serial)?;
    let pid = match launch {
        Some(args) => launch_bridge(&link, args, log)?,
        None => 0,
    };
    link.open_stream(BRIDGE_ENTRY, pid)
}

/// A fake core.link over in-process pipes, for tests.
#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::sync::mpsc::SyncSender;

    /// The goggles' side: frames the client wrote, and a way to send frames to it.
    pub(crate) struct Goggles {
        pub(crate) from_client: Receiver<Vec<u8>>,
        pub(crate) to_client: SyncSender<Vec<u8>>,
    }

    impl Goggles {
        pub(crate) fn next(&self) -> (u8, Vec<u8>) {
            let f = self.from_client.recv_timeout(Duration::from_secs(5)).expect("a frame from the client");
            let mut r = FrameReader::default();
            r.push(&f).pop().expect("one frame per transfer")
        }
        pub(crate) fn next_message(&self) -> pb::client_message::Body {
            loop {
                let (ch, payload) = self.next();
                if ch == 0 {
                    return pb::ClientMessage::decode(&payload[..]).unwrap().body.unwrap();
                }
            }
        }
        pub(crate) fn next_request(&self) -> pb::Request {
            match self.next_message() {
                pb::client_message::Body::Request(r) => r,
                other => panic!("expected a request, got {other:?}"),
            }
        }
        pub(crate) fn send(&self, body: pb::server_message::Body) {
            self.to_client.send(frame_bytes(0, &pb::ServerMessage { body: Some(body) }.encode_to_vec())).unwrap();
        }
        pub(crate) fn answer(&self, id: u32, code: pb::Code, body: Option<pb::response::Body>) {
            self.send(pb::server_message::Body::Response(pb::Response { id, code: code as i32, message: String::new(), body }));
        }
        pub(crate) fn welcome(&self, protocol: u32) {
            assert!(matches!(self.next_message(), pb::client_message::Body::Hello(h) if h.protocol == PROTOCOL as u32));
            self.send(pb::server_message::Body::Welcome(pb::Welcome { protocol, version: "test".into() }));
        }
    }

    struct PipeRead(Receiver<Vec<u8>>);
    impl Read for PipeRead {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.recv_timeout(Duration::from_millis(20)) {
                Ok(b) => {
                    buf[..b.len()].copy_from_slice(&b);
                    Ok(b.len())
                }
                Err(mpsc::RecvTimeoutError::Timeout) => Err(ErrorKind::TimedOut.into()),
                Err(mpsc::RecvTimeoutError::Disconnected) => Err(ErrorKind::BrokenPipe.into()),
            }
        }
    }
    struct PipeWrite(SyncSender<Vec<u8>>);
    impl FrameWrite for PipeWrite {
        fn write_frame(&mut self, bytes: &[u8]) -> std::io::Result<()> {
            self.0.send(bytes.to_vec()).map_err(|_| std::io::Error::from(ErrorKind::BrokenPipe))
        }
    }

    pub(crate) fn pair() -> (ControlLink, Goggles) {
        let (tx_c, rx_c) = mpsc::sync_channel(64);
        let (tx_g, rx_g) = mpsc::sync_channel(64);
        let link = ControlLink::start(PipeRead(rx_g), PipeWrite(tx_c), 10);
        (link, Goggles { from_client: rx_c, to_client: tx_g })
    }

    pub(crate) fn connected() -> (Arc<ControlLink>, Goggles) {
        let (link, g) = pair();
        let t = std::thread::spawn(move || {
            g.welcome(PROTOCOL as u32);
            g
        });
        let link = link.hello("test").unwrap();
        (Arc::new(link), t.join().unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::fake::*;
    use super::*;

    fn hello() -> pb::ClientMessage {
        pb::ClientMessage {
            body: Some(pb::client_message::Body::Hello(pb::Hello {
                role: pb::Role::PcApp as i32,
                protocol: PROTOCOL as u32,
                client: "test".into(),
            })),
        }
    }

    #[test]
    fn frame_header_is_magic_version_channel_length() {
        let f = frame(&hello());
        assert_eq!(&f[..4], &[b'T', 1, 0, 0]);
        assert_eq!(u32::from_le_bytes(f[4..8].try_into().unwrap()) as usize, f.len() - FRAME_HEADER);
        assert_eq!(pb::ClientMessage::decode(&f[FRAME_HEADER..]).unwrap(), hello());
        let s = frame_bytes(7, &[1, 2, 3]);
        assert_eq!(s, [b'T', 1, 7, 0, 3, 0, 0, 0, 1, 2, 3]);
    }

    #[test]
    fn reader_joins_pieces_and_drops_foreign_frames() {
        let f = frame(&hello());
        let mut r = FrameReader::default();
        assert!(r.push(&f[..5]).is_empty());
        assert_eq!(r.push(&f[5..]), vec![(0, f[FRAME_HEADER..].to_vec())]);
        // another version, byte 3 not 0, not ours: dropped, the next transfer starts fresh
        for bad in [[b'T', 2, 0, 0], [b'T', 1, 0, 1], [b'X', 1, 0, 0]] {
            let mut g = f.clone();
            g[..4].copy_from_slice(&bad);
            assert!(r.push(&g).is_empty());
        }
        let two = [f.clone(), frame_bytes(3, &[9; 10])].concat();
        let got = r.push(&two);
        assert_eq!(got.len(), 2);
        assert_eq!(got[1], (3, vec![9; 10]));
    }

    #[test]
    fn frame_size_limits_depend_on_the_channel() {
        let mut r = FrameReader::default();
        assert_eq!(r.push(&frame_bytes(1, &vec![0; STREAM_CHUNK])).len(), 1);
        // a control message is at most 16 KiB, a stream frame at most 64 KiB
        assert!(r.push(&frame_bytes(0, &vec![0; PAYLOAD_MAX + 1])).is_empty());
        assert!(r.push(&frame_bytes(1, &vec![0; STREAM_CHUNK + 1])).is_empty());
        assert_eq!(r.push(&frame_bytes(0, &vec![0; PAYLOAD_MAX])).len(), 1);
    }

    #[test]
    fn stream_frames_go_first_but_control_waits_at_most_16() {
        let o = |channel: u8| Outgoing { channel, bytes: vec![0; STREAM_CHUNK + FRAME_HEADER], done: None };
        let mut q = OutQueues::default();
        for _ in 0..20 {
            q.stream.push_back(o(1));
        }
        q.control.push_back(Outgoing { channel: 0, bytes: vec![0; 20], done: None });
        let order: Vec<u8> = std::iter::from_fn(|| q.next().map(|o| o.channel)).collect();
        // 16 full stream frames (1 MiB plus headers) pass, then the control frame
        assert_eq!(order.iter().position(|c| *c == 0), Some(16));
        assert_eq!(order.len(), 21);
        // nothing waits: control goes at once
        let mut q = OutQueues::default();
        q.control.push_back(o(0));
        q.stream.push_back(o(2));
        assert_eq!(q.next().unwrap().channel, 2);
        assert_eq!(q.next().unwrap().channel, 0);
    }

    #[test]
    fn chunks_cut_parts_into_stream_frames() {
        let a = vec![1u8; 5];
        let b = vec![2u8; 7];
        let parts: [&[u8]; 3] = [&a, &[], &b];
        let got: Vec<Vec<u8>> = Chunks::new(&parts, 4).collect();
        assert_eq!(got, vec![vec![1, 1, 1, 1], vec![1, 2, 2, 2], vec![2, 2, 2, 2]]);
        assert_eq!(Chunks::new(&[&[][..]], 4).count(), 0);
    }

    #[test]
    fn older_goggles_need_an_update_and_newer_ones_a_newer_eyepiece_pc() {
        let w = |protocol| pb::Welcome { protocol, version: "0.4.0".into() };
        let e = check_protocol(&w(1)).unwrap_err();
        assert!(e.contains("0.4.0") && e.contains("update tinkerglass on the goggles first"), "{e}");
        let e = check_protocol(&w(3)).unwrap_err();
        assert!(e.contains("update pcdisplay"), "{e}");
        assert!(check_protocol(&w(PROTOCOL as u32)).is_ok());
    }

    #[test]
    fn welcome_of_protocol_1_still_decodes() {
        // a V1 server's Welcome had the interface (3) and capabilities (4): skipped, the rest reads
        let mut bytes = pb::Welcome { protocol: 1, version: "0.4.0".into() }.encode_to_vec();
        bytes.extend_from_slice(&[0x18, 1, 0x22, 2, 1, 2]);
        let w = pb::Welcome::decode(&bytes[..]).unwrap();
        assert_eq!((w.protocol, w.version.as_str()), (1, "0.4.0"));
        assert!(check_protocol(&w).unwrap_err().contains("update tinkerglass"));
    }

    #[test]
    fn hello_skips_what_came_before_the_welcome_and_checks_the_protocol() {
        let (link, g) = pair();
        let t = std::thread::spawn(move || {
            // a reply queued for an earlier client, and the Closing a connection without Hello gets
            g.answer(7, pb::Code::Ok, None);
            g.send(pb::server_message::Body::Event(pb::Event {
                body: Some(pb::event::Body::Closing(pb::Closing { reason: "say hello".into() })),
            }));
            g.welcome(PROTOCOL as u32);
            g
        });
        let link = link.hello("test").unwrap();
        assert_eq!(link.welcome.protocol, PROTOCOL as u32);
        assert!(link.alive());
        drop(t.join().unwrap());

        let (link, g) = pair();
        let t = std::thread::spawn(move || {
            g.welcome(1);
            g
        });
        let e = link.hello("test").err().unwrap();
        assert!(e.contains("update tinkerglass"), "{e}");
        drop(t.join().unwrap());
    }

    #[test]
    fn requests_get_their_answers_in_any_order_and_events_queue() {
        let (link, g) = connected();
        let a = {
            let link = link.clone();
            std::thread::spawn(move || link.get_manifest("sounds"))
        };
        let r1 = g.next_request();
        let b = {
            let link = link.clone();
            std::thread::spawn(move || link.status())
        };
        let r2 = g.next_request();
        g.send(pb::server_message::Body::Event(pb::Event {
            body: Some(pb::event::Body::Config(pb::ConfigChanged { r#mod: "sounds".into() })),
        }));
        let status = pb::Status { version: "0.5.0".into(), ..Default::default() };
        g.answer(r2.id, pb::Code::Ok, Some(pb::response::Body::Status(status)));
        let manifest = pb::ModManifest { r#mod: "sounds".into(), manifest: "{}".into() };
        g.answer(r1.id, pb::Code::Ok, Some(pb::response::Body::Manifest(manifest)));
        assert_eq!(b.join().unwrap().unwrap().version, "0.5.0");
        assert_eq!(a.join().unwrap().unwrap(), "{}");
        let e = link.poll_event(Duration::from_secs(1)).unwrap().unwrap();
        assert!(matches!(e.body, Some(pb::event::Body::Config(c)) if c.r#mod == "sounds"));
        assert!(link.poll_event(Duration::from_millis(10)).unwrap().is_none());
        // the server ends: everything fails, poll_event says so
        g.send(pb::server_message::Body::Event(pb::Event {
            body: Some(pb::event::Body::Closing(pb::Closing { reason: "the session stopped".into() })),
        }));
        let e = link.poll_event(Duration::from_secs(1)).unwrap_err();
        assert!(e.contains("the session stopped"), "{e}");
        assert!(!link.alive());
        assert!(link.status().unwrap_err().contains("gone"));
    }

    #[test]
    fn a_stream_carries_bytes_both_ways_and_ends_from_either_side() {
        let (link, g) = connected();
        let opener = {
            let link = link.clone();
            std::thread::spawn(move || link.open_stream(BRIDGE_ENTRY, 42))
        };
        let r = g.next_request();
        assert!(matches!(&r.body, Some(pb::request::Body::StreamOpen(o)) if o.service == "pcdisplay" && o.pid == 42));
        g.answer(r.id, pb::Code::Ok, Some(pb::response::Body::StreamOpened(pb::StreamOpened { channel: 3 })));
        // its first bytes may come before the opener picked the stream up
        g.to_client.send(frame_bytes(3, b"info")).unwrap();
        let stream = opener.join().unwrap().unwrap();
        assert_eq!(stream.channel, 3);
        let mut reader = stream.reader();
        let mut buf = [0u8; 2];
        let mut got = Vec::new();
        while got.len() < 4 {
            match reader.read(&mut buf) {
                Ok(n) => got.extend_from_slice(&buf[..n]),
                Err(e) => assert_eq!(e.kind(), ErrorKind::TimedOut),
            }
        }
        assert_eq!(got, b"info");

        // a large write goes in 64 KiB frames of the stream's channel
        let big = vec![5u8; STREAM_CHUNK + 10];
        let writer = std::thread::spawn(move || {
            stream.write_parts(&[&[1u8, 2][..], &big[..]]).unwrap();
            stream
        });
        let (c1, p1) = g.next();
        let (c2, p2) = g.next();
        assert_eq!((c1, p1.len(), c2, p2.len()), (3, STREAM_CHUNK, 3, 12));
        let stream = writer.join().unwrap();

        // the goggles end it: the reader hears why, writes fail
        g.send(pb::server_message::Body::Event(pb::Event {
            body: Some(pb::event::Body::StreamClosed(pb::StreamClosed { channel: 3, reason: "the mod closed the stream".into() })),
        }));
        let e = loop {
            match reader.read(&mut buf) {
                Err(e) if e.kind() == ErrorKind::TimedOut => continue,
                other => break other.unwrap_err(),
            }
        };
        assert_eq!(e.kind(), ErrorKind::ConnectionAborted);
        assert!(e.to_string().contains("the mod closed the stream"));
        assert!(stream.write_parts(&[&b"x"[..]]).is_err());
        // a stream that ended already is not closed again
        stream.close();
        drop(stream);
        assert!(link.alive());

        // our end: StreamClose with the channel, answered
        let opener = {
            let link = link.clone();
            std::thread::spawn(move || link.open_stream(BRIDGE_ENTRY, 0))
        };
        let r = g.next_request();
        g.answer(r.id, pb::Code::Ok, Some(pb::response::Body::StreamOpened(pb::StreamOpened { channel: 4 })));
        let stream = opener.join().unwrap().unwrap();
        let closer = std::thread::spawn(move || stream.close());
        let r = g.next_request();
        assert!(matches!(r.body, Some(pb::request::Body::StreamClose(c)) if c.channel == 4));
        g.answer(r.id, pb::Code::Ok, None);
        closer.join().unwrap();
    }

    #[test]
    fn a_refused_stream_names_the_reason() {
        let (link, g) = connected();
        let opener = {
            let link = link.clone();
            std::thread::spawn(move || link.open_stream(BRIDGE_ENTRY, 42))
        };
        let r = g.next_request();
        g.send(pb::server_message::Body::Response(pb::Response {
            id: r.id,
            code: pb::Code::NotFound as i32,
            message: "pcdisplay offers no stream now (is it running?)".into(),
            body: None,
        }));
        let e = opener.join().unwrap().err().unwrap();
        assert!(e.contains("offers no stream") && e.contains("0.6.0"), "{e}");
    }

    #[test]
    fn an_unread_stream_over_the_limit_is_closed() {
        let (link, g) = connected();
        let opener = {
            let link = link.clone();
            std::thread::spawn(move || link.open_stream(BRIDGE_ENTRY, 0))
        };
        let r = g.next_request();
        g.answer(r.id, pb::Code::Ok, Some(pb::response::Body::StreamOpened(pb::StreamOpened { channel: 1 })));
        let stream = opener.join().unwrap().unwrap();
        let feeder = std::thread::spawn({
            let to = g.to_client.clone();
            move || {
                for _ in 0..=STREAM_RECV_MAX / STREAM_CHUNK {
                    to.send(frame_bytes(1, &vec![0; STREAM_CHUNK])).unwrap();
                }
            }
        });
        let r = g.next_request();
        assert!(matches!(r.body, Some(pb::request::Body::StreamClose(c)) if c.channel == 1));
        feeder.join().unwrap();
        assert!(stream.ended().unwrap().contains("unread"));
        assert!(link.alive(), "the connection stays");
    }
}
