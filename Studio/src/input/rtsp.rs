use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::collections::BTreeMap;
use std::io::Read;
use std::net::TcpStream;

const PREFIX: &[u8] = &[0, 0, 0, 1];
const MAX_NAL: usize = 4 * 1024 * 1024;
const MAX_HEADER: usize = 16384;
const MAX_BODY: usize = 128 * 1024;
fn bad() -> io::Error {
    invalid("Invalid RTSP response")
}
pub(super) fn endpoint(id: &str) -> io::Result<(SocketAddrV4, &str, Option<&str>)> {
    if id.len() > 2048 || !id.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(invalid("Invalid RTSP address"));
    }
    let (url, iface) = match id.split_once('#') {
        Some((url, name))
            if !name.is_empty()
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)) =>
        {
            (url, Some(name))
        }
        Some(_) => return Err(invalid("Invalid adapter")),
        None => (id, None),
    };
    let host = url
        .strip_prefix("rtsp://")
        .ok_or_else(bad)?
        .split('/')
        .next()
        .ok_or_else(bad)?;
    let (ip, port) = host.split_once(':').unwrap_or((host, "554"));
    let ip = ip
        .parse::<Ipv4Addr>()
        .map_err(|_| invalid("Invalid IPv4 address"))?;
    let port = port.parse::<u16>().map_err(|_| invalid("Invalid port"))?;
    if !ip.is_private() || port == 0 || ip.is_broadcast() {
        return Err(invalid("Use a private IPv4 address and a valid port"));
    }
    Ok((SocketAddrV4::new(ip, port), url, iface))
}

fn target(base: &str, value: &str) -> io::Result<String> {
    if value.is_empty() || value == "*" {
        return Ok(base.to_owned());
    }
    if value.starts_with("//") || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(bad());
    }
    // RTSP control paths may refer to a different host behind a bridge.
    // Never change the actual connection or the configured authority.
    let path = if value
        .get(..7)
        .is_some_and(|s| s.eq_ignore_ascii_case("rtsp://"))
    {
        let Some(i) = value[7..].find('/') else {
            return Ok(base.to_owned());
        };
        &value[7 + i..]
    } else if value.contains("://") {
        return Err(bad());
    } else {
        value
    };
    if path.starts_with('/') {
        let end = base[7..].find('/').map_or(base.len(), |i| 7 + i);
        Ok(format!("{}{path}", &base[..end]))
    } else {
        Ok(format!("{}/{path}", base.trim_end_matches('/')))
    }
}
fn option<'a>(s: &'a str, k: &str) -> Option<&'a str> {
    s.split(';')
        .filter_map(|s| s.split_once('='))
        .find_map(|(name, val)| name.trim().eq_ignore_ascii_case(k).then(|| val.trim()))
}
#[derive(Default)]
struct Rtp {
    kind: u8,
    channel: u8,
    last: Option<(u16, [u8; 8])>,
    fragment: Vec<u8>,
    complete: Vec<u8>,
}
impl Rtp {
    fn payload(&mut self, b: &[u8]) -> Option<&[u8]> {
        if b.len() < 12 || b[0] >> 6 != 2 || (b[1] & 127) != self.kind {
            return None;
        }
        let seq = u16::from_be_bytes([b[2], b[3]]);
        let origin = b[4..12].try_into().ok()?;
        if self.last == Some((seq, origin)) {
            return None;
        }
        if self.last != Some((seq.wrapping_sub(1), origin)) {
            self.fragment.clear()
        }
        self.last = Some((seq, origin));
        let mut start = 12 + 4 * (b[0] & 15) as usize;
        if b[0] & 16 != 0 {
            let ext = b.get(start..start + 4)?;
            start += 4 + 4 * u16::from_be_bytes([ext[2], ext[3]]) as usize;
        }
        let pad = if b[0] & 32 != 0 {
            let n = *b.last()?;
            if n == 0 {
                self.fragment.clear();
                return None;
            }
            n as usize
        } else {
            0
        };
        if start + pad >= b.len() || b[start] & 128 != 0 {
            self.fragment.clear();
            return None;
        }
        let data = &b[start..b.len() - pad];
        let kind = data[0] & 31;
        self.complete.clear();
        if kind != 28 {
            self.fragment.clear()
        }
        match kind {
            1..=23 => {
                self.complete.extend_from_slice(PREFIX);
                self.complete.extend_from_slice(data);
            }
            24 => {
                let mut d = &data[1..];
                while !d.is_empty() {
                    let size = u16::from_be_bytes([d[0], *d.get(1)?]) as usize;
                    let unit = d.get(2..size + 2)?;
                    if size == 0 || unit[0] & 128 != 0 || !(1..=23).contains(&(unit[0] & 31)) {
                        return None;
                    }
                    self.complete.extend_from_slice(PREFIX);
                    self.complete.extend_from_slice(unit);
                    d = &d[size + 2..];
                }
            }
            28 => {
                if data.len() < 3 {
                    self.fragment.clear();
                    return None;
                }
                let f = data[1];
                let original = (data[0] & 224) | (f & 31);
                if f & 192 == 192 || !(1..=23).contains(&(f & 31)) {
                    self.fragment.clear();
                    return None;
                }
                if f & 128 != 0 {
                    self.fragment.clear();
                    self.fragment.extend_from_slice(PREFIX);
                    self.fragment.push(original);
                }
                if self.fragment.get(4) != Some(&original)
                    || self.fragment.len() + data.len() - 2 > MAX_NAL
                {
                    self.fragment.clear();
                    return None;
                }
                self.fragment.extend_from_slice(&data[2..]);
                if f & 64 == 0 {
                    return None;
                }
                std::mem::swap(&mut self.complete, &mut self.fragment);
            }
            _ => return None,
        }
        (!self.complete.is_empty()).then_some(&self.complete)
    }
}
struct Session {
    url: String,
    seq: u64,
    session: String,
    interval: Duration,
    request: Instant,
    last_video: Instant,
    rtp: Rtp,
    parameters: Vec<u8>,
    waiting: bool,
}
impl Session {
    fn new(url: &str) -> Self {
        Self {
            url: url.into(),
            seq: 0,
            session: String::new(),
            interval: Duration::from_secs(15),
            request: Instant::now(),
            last_video: Instant::now(),
            rtp: Rtp::default(),
            parameters: vec![],
            waiting: false,
        }
    }
    fn request(
        &mut self,
        net: &mut impl Write,
        verb: &str,
        track: Option<&str>,
        extra: &str,
    ) -> io::Result<()> {
        self.seq += 1;
        self.request = Instant::now();
        self.waiting = true;
        let sid = if self.session.is_empty() {
            String::new()
        } else {
            format!("Session: {}\r\n", self.session)
        };
        let uri = track.unwrap_or(&self.url);
        let line = format!(
            "{verb} {uri} RTSP/1.0\r\nCSeq: {}\r\nUser-Agent: FPVStudio\r\n{sid}{extra}\r\n",
            self.seq
        );
        net.write_all(line.as_bytes())
    }
    fn select(&mut self, base: &str, sdp: &str) -> io::Result<String> {
        fn control(lines: &[&str]) -> String {
            lines
                .iter()
                .find_map(|s| {
                    s.get(..10)
                        .filter(|k| k.eq_ignore_ascii_case("a=control:"))
                        .map(|_| s[10..].trim().to_owned())
                })
                .unwrap_or_default()
        }
        let lines: Vec<_> = sdp.lines().map(str::trim).collect();
        let start = lines
            .iter()
            .position(|l| l.starts_with("m="))
            .ok_or_else(bad)?;
        self.url = target(base, &control(&lines[..start]))?;
        for (i, l) in lines.iter().enumerate().skip(start) {
            if !l.starts_with("m=video ") {
                continue;
            }
            let attrs = &lines[i + 1..];
            let attrs = &attrs[..attrs
                .iter()
                .position(|l| l.starts_with("m="))
                .unwrap_or(attrs.len())];
            for payload in l
                .split_whitespace()
                .skip(3)
                .filter_map(|p| p.parse::<u8>().ok())
                .filter(|p| *p < 128)
                .take(128)
            {
                let map = format!("a=rtpmap:{payload} H264/");
                if !attrs.iter().any(|a| {
                    a.get(..map.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(&map))
                }) {
                    continue;
                }
                let key = format!("a=fmtp:{payload} ");
                if let Some(fmt) = attrs.iter().find(|a| {
                    a.get(..key.len())
                        .is_some_and(|s| s.eq_ignore_ascii_case(&key))
                }) {
                    let fields = &fmt[key.len()..];
                    if option(fields, "packetization-mode") == Some("2") {
                        return Err(bad());
                    }
                    if let Some(sets) = option(fields, "sprop-parameter-sets") {
                        for enc in sets.split(',') {
                            let nal = STANDARD.decode(enc.trim()).map_err(|_| bad())?;
                            if nal.len() > 16384
                                || !matches!(nal.first().map(|b| b & 31), Some(7 | 8))
                            {
                                return Err(bad());
                            }
                            self.parameters.extend_from_slice(PREFIX);
                            self.parameters.extend_from_slice(&nal);
                        }
                    }
                }
                self.rtp.kind = payload;
                return target(base, &control(attrs));
            }
        }
        Err(invalid("Walksnail requires H.264 video"))
    }
    // Returns the number of bytes consumed, or zero for an incomplete packet.
    fn consume(
        &mut self,
        b: &[u8],
        net: &mut impl Write,
        sink: &mut impl Write,
    ) -> io::Result<usize> {
        if b.len() < 4 {
            return Ok(0);
        }
        if b[0] == b'$' {
            let end = 4 + u16::from_be_bytes([b[2], b[3]]) as usize;
            if b.len() < end {
                return Ok(0);
            }
            if self.seq >= 3 && b[1] == self.rtp.channel {
                if let Some(frame) = self.rtp.payload(&b[4..end]) {
                    if !self.parameters.is_empty() {
                        sink.write_all(&self.parameters)?;
                        self.parameters.clear()
                    }
                    sink.write_all(frame)?;
                    self.last_video = Instant::now();
                }
            }
            return Ok(end);
        }
        let Some(head) = b.windows(4).position(|w| w == b"\r\n\r\n") else {
            if b.len() > MAX_HEADER + 3 {
                return Err(bad());
            }
            return Ok(0);
        };
        if !self.waiting || head > MAX_HEADER {
            return Err(bad());
        }
        let mut lines = std::str::from_utf8(&b[..head])
            .map_err(|_| bad())?
            .split("\r\n");
        let mut status = lines.next().ok_or_else(bad)?.split_whitespace();
        if status.next() != Some("RTSP/1.0") {
            return Err(bad());
        }
        let code = status
            .next()
            .ok_or_else(bad)?
            .parse::<u16>()
            .map_err(|_| bad())?;
        if code != 200 {
            return Err(invalid(&format!("RTSP {code}")));
        }
        let mut fields = BTreeMap::new();
        for l in lines {
            let (k, v) = l.split_once(':').ok_or_else(bad)?;
            let key = k.to_ascii_lowercase();
            if fields.insert(key.clone(), v.trim()).is_some()
                && matches!(
                    key.as_str(),
                    "cseq" | "content-length" | "session" | "transport"
                )
            {
                return Err(bad());
            }
        }
        let get = |k: &str| fields.get(k).copied().unwrap_or("");
        if get("cseq").parse::<u64>() != Ok(self.seq) {
            return Err(bad());
        }
        let len = fields
            .get("content-length")
            .unwrap_or(&"0")
            .parse::<usize>()
            .map_err(|_| bad())?;
        if len > MAX_BODY {
            return Err(bad());
        }
        let end = head + 4 + len;
        if b.len() < end {
            return Ok(0);
        }
        self.waiting = false;
        match self.seq {
            1 => {
                let base = target(
                    &self.url,
                    fields
                        .get("content-base")
                        .copied()
                        .unwrap_or(get("content-location")),
                )?;
                let track = self.select(
                    &base,
                    std::str::from_utf8(&b[head + 4..end]).map_err(|_| bad())?,
                )?;
                self.request(
                    net,
                    "SETUP",
                    Some(&track),
                    "Transport: RTP/AVP/TCP;unicast;interleaved=0-1\r\n",
                )?;
            }
            2 => {
                let sid = get("session");
                let id = sid.split(';').next().unwrap_or("").trim();
                if id.is_empty() || !id.bytes().all(|b| b.is_ascii_graphic()) {
                    return Err(bad());
                }
                self.session = id.into();
                if let Some(ttl) = option(sid, "timeout")
                    .and_then(|v| v.parse::<u32>().ok())
                    .filter(|n| *n > 0)
                {
                    self.interval = Duration::from_millis(ttl.min(30) as u64 * 500);
                }
                let t = get("transport");
                if !t
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .eq_ignore_ascii_case("RTP/AVP/TCP")
                {
                    return Err(invalid("RTSP/TCP required"));
                }
                let mut channels = option(t, "interleaved").ok_or_else(bad)?.split('-');
                self.rtp.channel = channels
                    .next()
                    .ok_or_else(bad)?
                    .parse()
                    .map_err(|_| bad())?;
                if let Some(other) = channels.next() {
                    if other.parse::<u8>().map_err(|_| bad())? == self.rtp.channel
                        || channels.next().is_some()
                    {
                        return Err(bad());
                    }
                }
                self.request(net, "PLAY", None, "Range: npt=0.000-\r\n")?;
            }
            _ => {}
        }
        Ok(end)
    }
    fn pump(
        &mut self,
        mut net: TcpStream,
        sink: &mut impl Write,
        stop: &AtomicBool,
    ) -> io::Result<()> {
        net.set_read_timeout(Some(Duration::from_millis(150)))?;
        net.set_write_timeout(Some(Duration::from_secs(1)))?;
        net.set_nodelay(true)?;
        self.request(&mut net, "DESCRIBE", None, "Accept: application/sdp\r\n")?;
        let mut pending = Vec::with_capacity(65536);
        let mut buf = [0; 32768];
        while !stop.load(Ordering::Acquire) {
            if self.last_video.elapsed() > Duration::from_secs(12)
                || self.waiting && self.request.elapsed() > Duration::from_secs(12)
            {
                return Err(invalid("RTSP timeout"));
            }
            if !self.waiting && self.request.elapsed() >= self.interval {
                self.request(&mut net, "OPTIONS", None, "")?
            }
            let n = match net.read(&mut buf) {
                Ok(0) => return Err(invalid("RTSP disconnected")),
                Ok(n) => n,
                Err(e) if timeout(&e) => continue,
                Err(e) => return Err(e),
            };
            pending.extend_from_slice(&buf[..n]);
            let mut used = 0;
            loop {
                let n = self.consume(&pending[used..], &mut net, sink)?;
                if n == 0 {
                    break;
                }
                used += n;
            }
            pending.drain(..used);
            if pending.len() > MAX_BODY + MAX_HEADER + 4 {
                return Err(bad());
            }
        }
        if !self.session.is_empty() {
            let _ = self.request(&mut net, "TEARDOWN", None, "");
        }
        Ok(())
    }
}
pub(super) fn stream(id: &str, sink: &mut impl Write, stop: &AtomicBool) -> io::Result<()> {
    let (addr, url, interface) = endpoint(id)?;
    let socket = Socket::new(Domain::IPV4, Type::STREAM, None)?;
    if let Some(id) = interface {
        platform::pin(&socket, id)?
    }
    socket.connect_timeout(&addr.into(), Duration::from_secs(5))?;
    Session::new(url).pump(socket.into(), sink, stop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, sync::Barrier, thread};
    #[test]
    fn private_only() {
        for value in [
            "rtsp://192.168.42.1:554/#en1",
            "rtsp://10.1.1.3:8554/pilot",
            "rtsp://172.31.0.1",
        ] {
            assert!(valid_endpoint(value))
        }
        for value in [
            "rtsp://192.168.42.1:0",
            "rtsp://8.8.8.8",
            "rtsp://172.32.0.1",
            "rtsp://127.0.0.1",
            "rtsp://host.example",
            "rtsp://user@192.168.42.1",
            "rtsp://10.1.1.1/a\r\nSession: fake",
        ] {
            assert!(!valid_endpoint(value))
        }
    }
    fn packet(seq: u16, payload: &[u8]) -> Vec<u8> {
        let mut b = vec![0x80, 0xe0, 0, 0, 0, 0, 0, 1, 1, 2, 3, 4];
        b[2..4].copy_from_slice(&seq.to_be_bytes());
        b.extend_from_slice(payload);
        b
    }
    #[test]
    fn fragments_and_aggregates() {
        let mut r = Rtp {
            kind: 96,
            ..Default::default()
        };
        let first = packet(65535, &[0x7c, 0x85, 1]);
        assert!(r.payload(&first).is_none());
        assert!(r.payload(&first).is_none());
        assert_eq!(
            r.payload(&packet(0, &[0x7c, 0x45, 2])).unwrap(),
            [0, 0, 0, 1, 0x65, 1, 2]
        );
        assert!(r.payload(&packet(1, &[0x7c, 0x85, 1])).is_none());
        assert!(r.payload(&packet(3, &[0x7c, 0x45, 3])).is_none());
        assert!(
            r.payload(&packet(4, &[0x78, 0, 1, 0x61, 0, 4, 0x62]))
                .is_none()
        );
        assert_eq!(
            r.payload(&packet(5, &[0x78, 0, 2, 0x67, 1, 0, 2, 0x68, 2]))
                .unwrap(),
            [0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2]
        );
    }
    #[test]
    fn malformed_headers() {
        let mut session = Session::new("rtsp://192.168.42.1");
        session.request(&mut vec![], "DESCRIBE", None, "").unwrap();
        for bad in [
            "CSeq: 2",
            "CSeq: 1\r\nCSeq: 1",
            "CSeq: 1\r\nContent-Length: 131073",
            "CSeq: 1\r\nContent-Length: -1",
        ] {
            let msg = format!("RTSP/1.0 200 OK\r\n{bad}\r\n\r\n");
            assert!(
                session
                    .consume(msg.as_bytes(), &mut vec![], &mut vec![])
                    .is_err()
            )
        }
        assert!(
            session
                .consume(&vec![65; MAX_HEADER + 4], &mut vec![], &mut vec![])
                .is_err()
        );
    }
    #[test]
    fn reject_non_h264() {
        let mut session = Session::new("rtsp://192.168.42.1");
        for bad in [
            "m=video 0 RTP/AVP 96\na=rtpmap:96 H265/90000",
            "m=video 0 RTP/AVP 96\na=rtpmap:96 H264/90000\na=fmtp:96 packetization-mode=2",
        ] {
            assert!(session.select("rtsp://192.168.42.1", bad).is_err())
        }
    }
    struct Sink<'a>(&'a AtomicBool, Vec<u8>);
    impl Write for Sink<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.1.extend_from_slice(bytes);
            if self.1.len() >= 18 {
                self.0.store(true, Ordering::Release)
            }
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    #[test]
    fn four_interleaved_sessions() {
        let barrier = Barrier::new(4);
        thread::scope(|s| {
            for i in 1..=4u8 {
                let listener = TcpListener::bind("127.0.0.1:0").unwrap();
                let addr = listener.local_addr().unwrap();
                let tcp = TcpStream::connect(addr).unwrap();
                let (mut peer, _) = listener.accept().unwrap();
                peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                let barrier = &barrier;
                s.spawn(move || {
                    barrier.wait();
                    let stop = AtomicBool::new(false);
                    let mut sink = Sink(&stop, vec![]);
                    Session::new("rtsp://10.1.1.3:8554/pilot")
                        .pump(tcp, &mut sink, &stop)
                        .unwrap();
                    assert_eq!(
                        sink.1,
                        [
                            0, 0, 0, 1, 0x67, 0x42, 0, 0, 0, 1, 0x68, 1, 0, 0, 0, 1, 0x65, i
                        ]
                    );
                });
                s.spawn(move||{
                    for (n,verb) in ["DESCRIBE","SETUP","PLAY","TEARDOWN"].into_iter().enumerate(){
                        let mut buf=Vec::new();
                        while !buf.ends_with(b"\r\n\r\n"){
                            let mut byte=[0];
                            peer.read_exact(&mut byte).unwrap();
                            buf.push(byte[0]);
                            assert!(buf.len()<8192);
                        }
                        let command=String::from_utf8(buf).unwrap();
                        assert!(command.starts_with(&format!("{verb} rtsp://10.1.1.3:8554/")));
                        if n==1{assert!(command.contains("/live/video RTSP/1.0"))}
                        if n>=2{assert!(command.contains(&format!("Session: test{i}\r\n")))}
                        if n==3{break}
                        let body=if n==0{"m=audio 0 RTP/AVP 0\r\nm=video 0 RTP/AVP 96\r\na=rtpmap:96 H264/90000\r\na=fmtp:96 packetization-mode=1;sprop-parameter-sets=Z0I=,aAE=\r\na=control:rtsp://192.168.42.1/live/video\r\n"}else{""};
                        let extra=if n==1{format!("Session: test{i};timeout=60\r\nTransport: RTP/AVP/TCP;unicast;interleaved=2-3\r\n")}else{String::new()};
                        let mut response=format!("RTSP/1.0 200 OK\r\nCSeq: {}\r\n{extra}Content-Length: {}\r\n\r\n{body}",n+1,body.len()).into_bytes();
                        if n==2{
                            for ch in [3,2]{response.extend_from_slice(&[b'$',ch,0,14]);response.extend_from_slice(&packet(1,&[0x65,if ch==2{i}else{99}]))}
                        }
                        for chunk in response.chunks(7){peer.write_all(chunk).unwrap()}
                    }
                });
            }
        });
    }
}
