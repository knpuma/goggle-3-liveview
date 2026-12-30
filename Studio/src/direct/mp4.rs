//! Single-track AVC in ISO BMFF. Only progressive, non-reordered streams
//! qualify. The sample payloads go straight to disk; only one size and one
//! sync bit per picture are kept. All media lengths use 64-bit arithmetic.
use super::{Headers, MAX_FRAME, Res, START, err, timing};
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

const FTYP: &[u8] = b"\x00\x00\x00\x20ftypisom\x00\x00\x02\x00isomiso2avc1mp41";
const MEDIA: u64 = FTYP.len() as u64 + 16;
const KEY: u32 = 1 << 31;
const LIMIT: usize = 8 * 1024 * 1024;

pub(super) struct Mp4 {
    writer: Option<BufWriter<File>>,
    headers: Headers,
    size: (u16, u16),
    scale: u32,
    delta: u32,
    trim: u64,
    bytes: u64,
    samples: Vec<u32>,
    sync: u32,
}

fn clock(rate: f64) -> (u32, u32) {
    // Retain exact broadcast ratios. For measured rates use microhertz,
    // keeping the track and movie timescales identical for edit boundaries.
    if rate.fract() == 0. {
        return (rate as u32 * 1000, 1000);
    }
    for n in [24000, 30000, 48000, 60000, 120000] {
        if (rate - n as f64 / 1001.).abs() < 0.00001 {
            return (n, 1001);
        }
    }
    ((rate * 1_000_000.).round() as u32, 1_000_000)
}

impl Mp4 {
    pub(super) fn open(tmp: &Path, headers: &Headers, rate: f64, offset: f64) -> Res<Option<Self>> {
        let Some(size) = timing::dimensions(&headers.sps) else {
            return Ok(None);
        };
        if !(2..=4096).contains(&headers.pps.len())
            || headers.pps[0] & 0x9f != 8
            || !(4..=4096).contains(&headers.sps.len())
            || headers.sps[0] & 0x9f != 7
            || !(5.0..=240.0).contains(&rate)
            || !(-3.0..=0.0).contains(&offset)
        {
            return Ok(None);
        }
        let (scale, delta) = clock(rate);
        let trim = (-offset * rate).round() as u64 * u64::from(delta);
        let mut writer = BufWriter::with_capacity(64 * 1024, File::create_new(tmp).map_err(err)?);
        writer.write_all(FTYP).map_err(err)?;
        writer
            .write_all(b"\x00\x00\x00\x01mdat\0\0\0\0\0\0\0\0")
            .map_err(err)?;
        Ok(Some(Self {
            writer: Some(writer),
            headers: headers.clone(),
            size,
            scale,
            delta,
            trim,
            bytes: 0,
            samples: Vec::new(),
            sync: 0,
        }))
    }

    pub(super) fn write(&mut self, data: &[u8]) -> Res<()> {
        if data.len() > MAX_FRAME
            || !data.starts_with(START)
            || data.len() < 6
            || self.samples.len() >= LIMIT
        {
            return Err("MP4 · AVC sample".into());
        }
        let kind = data[4] & 31;
        let key = kind == 5;
        if !matches!(kind, 1 | 5) || (self.samples.is_empty() && !key) {
            return Err("MP4 · IDR".into());
        }
        let writer = self.writer.as_mut().ok_or("MP4 · Closed")?;
        let mut start = 4;
        // Annex B start codes are normalized by the producer. Emulation
        // prevention guarantees they cannot occur inside a NAL payload.
        for end in memchr::memmem::find_iter(&data[4..], START)
            .map(|p| p + 4)
            .chain(std::iter::once(data.len()))
        {
            let nal = &data[start..end];
            if nal.len() < 2 || nal[0] & 0x9f != kind || (nal[1] & 0x80 != 0) != (start == 4) {
                return Err("MP4 · Invalid AVC slice".into());
            }
            writer
                .write_all(&(nal.len() as u32).to_be_bytes())
                .map_err(err)?;
            writer.write_all(nal).map_err(err)?;
            start = end + 4;
        }
        self.bytes += data.len() as u64;
        self.samples
            .push(data.len() as u32 | if key { KEY } else { 0 });
        self.sync += u32::from(key);
        Ok(())
    }

    pub(super) fn finish(&mut self) -> Res<()> {
        let mut out = self.writer.take().ok_or("MP4 · Closed")?;
        let n = self.samples.len() as u32;
        let duration = u64::from(n) * u64::from(self.delta);
        if duration <= self.trim || self.sync == 0 {
            return Err("MP4 · Empty video".into());
        }
        let visible = duration - self.trim;
        let mut b = Boxes(Vec::with_capacity(1024));
        let moov = b.begin(b"moov");
        let mvhd = b.begin(b"mvhd");
        b.times(self.scale, visible);
        b.u32(1 << 16);
        b.u16(1 << 8);
        b.zeros(10);
        b.matrix();
        b.zeros(24);
        b.u32(2);
        b.end(mvhd);
        let trak = b.begin(b"trak");
        let tkhd = b.begin(b"tkhd");
        b.u32(0x01000007);
        b.zeros(16);
        b.u32(1);
        b.zeros(4);
        b.u64(visible);
        b.zeros(16);
        b.matrix();
        b.u32(u32::from(self.size.0) << 16);
        b.u32(u32::from(self.size.1) << 16);
        b.end(tkhd);
        if self.trim > 0 {
            let edts = b.begin(b"edts");
            let elst = b.begin(b"elst");
            b.u32(0x01000000);
            b.u32(1);
            b.u64(visible);
            b.u64(self.trim);
            b.u32(1 << 16);
            b.end(elst);
            b.end(edts);
        }
        let mdia = b.begin(b"mdia");
        let mdhd = b.begin(b"mdhd");
        b.times(self.scale, duration);
        b.u16(0x55c4); // und
        b.u16(0);
        b.end(mdhd);
        let hdlr = b.begin(b"hdlr");
        b.zeros(8);
        b.put(b"vide");
        b.zeros(12);
        b.put(b"FPV Studio\0");
        b.end(hdlr);
        let minf = b.begin(b"minf");
        let vmhd = b.begin(b"vmhd");
        b.u32(1);
        b.zeros(8);
        b.end(vmhd);
        let dinf = b.begin(b"dinf");
        let dref = b.begin(b"dref");
        b.u32(0);
        b.u32(1);
        let url = b.begin(b"url ");
        b.u32(1);
        b.end(url);
        b.end(dref);
        b.end(dinf);
        let stbl = b.begin(b"stbl");
        b.description(&self.headers, self.size);
        let stts = b.begin(b"stts");
        b.u32(0);
        b.u32(1);
        b.u32(n);
        b.u32(self.delta);
        b.end(stts);
        // All samples form one contiguous chunk starting immediately after
        // the extended-size mdat header. No offsets depend on movie length.
        let stsc = b.begin(b"stsc");
        b.u32(0);
        b.u32(1);
        b.u32(1);
        b.u32(n);
        b.u32(1);
        b.end(stsc);
        let co64 = b.begin(b"co64");
        b.u32(0);
        b.u32(1);
        b.u64(MEDIA);
        b.end(co64);
        // Stream large tables once instead of allocating another movie-sized
        // buffer. Both box lengths fit in u32 under the sample cap.
        let key_len = 16 + 4 * self.sync;
        let size_len = 20 + 4 * n;
        for pos in [stbl, minf, mdia, trak, moov] {
            b.close(pos, key_len + size_len);
        }
        b.u32(key_len);
        b.put(b"stss");
        b.u32(0);
        b.u32(self.sync);
        out.write_all(&b.0).map_err(err)?;
        for (i, s) in self.samples.iter().enumerate() {
            if s & KEY != 0 {
                out.write_all(&(i as u32 + 1).to_be_bytes()).map_err(err)?;
            }
        }
        out.write_all(&size_len.to_be_bytes()).map_err(err)?;
        out.write_all(b"stsz\0\0\0\0\0\0\0\0").map_err(err)?;
        out.write_all(&n.to_be_bytes()).map_err(err)?;
        for s in &self.samples {
            out.write_all(&(s & !KEY).to_be_bytes()).map_err(err)?;
        }
        out.seek(SeekFrom::Start(MEDIA - 8)).map_err(err)?;
        out.write_all(&(self.bytes + 16).to_be_bytes())
            .map_err(err)?;
        out.flush().map_err(err)
    }
}

struct Boxes(Vec<u8>);
impl Boxes {
    fn put(&mut self, data: &[u8]) {
        self.0.extend_from_slice(data);
    }
    fn zeros(&mut self, n: usize) {
        self.0.resize(self.0.len() + n, 0);
    }
    fn u16(&mut self, n: u16) {
        self.put(&n.to_be_bytes());
    }
    fn u32(&mut self, n: u32) {
        self.put(&n.to_be_bytes());
    }
    fn u64(&mut self, n: u64) {
        self.put(&n.to_be_bytes());
    }
    fn begin(&mut self, tag: &[u8; 4]) -> usize {
        let pos = self.0.len();
        self.u32(0);
        self.put(tag);
        pos
    }
    fn end(&mut self, pos: usize) {
        self.close(pos, 0);
    }
    fn close(&mut self, pos: usize, tail: u32) {
        let size = (self.0.len() - pos) as u32 + tail;
        self.0[pos..pos + 4].copy_from_slice(&size.to_be_bytes());
    }
    fn times(&mut self, scale: u32, duration: u64) {
        self.u32(1 << 24);
        self.zeros(16);
        self.u32(scale);
        self.u64(duration);
    }
    fn matrix(&mut self) {
        for n in [65536, 0, 0, 0, 65536, 0, 0, 0, 1 << 30] {
            self.u32(n);
        }
    }
    fn description(&mut self, h: &Headers, size: (u16, u16)) {
        let stsd = self.begin(b"stsd");
        self.u32(0);
        self.u32(1);
        let avc1 = self.begin(b"avc1");
        self.zeros(6);
        self.u16(1);
        self.zeros(16);
        self.u16(size.0);
        self.u16(size.1);
        self.u32(72 << 16);
        self.u32(72 << 16);
        self.zeros(4);
        self.u16(1);
        self.zeros(32);
        self.u16(24);
        self.u16(0xffff);
        let config = self.begin(b"avcC");
        self.put(&[1, h.sps[1], h.sps[2], h.sps[3], 0xff, 0xe1]);
        self.u16(h.sps.len() as u16);
        self.put(&h.sps);
        self.put(&[1]);
        self.u16(h.pps.len() as u16);
        self.put(&h.pps);
        if h.sps[1] == 100 {
            self.put(&[0xfd, 0xf8, 0xf8, 0]);
        }
        self.end(config);
        self.end(avc1);
        self.end(stsd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn probe() -> Headers {
        let bytes = include_bytes!("../media/probe.h264");
        let starts: Vec<_> = memchr::memmem::find_iter(bytes, START).collect();
        let sps = &bytes[starts[0] + 4..starts[1]];
        let rest = &bytes[starts[1] + 4..];
        let end = memchr::memmem::find(rest, &[0, 0, 1]).unwrap();
        Headers {
            sps: sps.into(),
            pps: rest[..end].into(),
        }
    }
    #[test]
    fn exact_broadcast_timebase_and_invalid_config() {
        assert_eq!(clock(60000. / 1001.), (60000, 1001));
        assert_eq!(clock(30.0), (30_000, 1_000));
        let path = std::env::temp_dir().join("unusable-fpv-config");
        assert!(
            Mp4::open(&path, &Headers::default(), 30., 0.)
                .unwrap()
                .is_none()
        );
        assert!(Mp4::open(&path, &probe(), f64::NAN, 0.).unwrap().is_none());
    }
    #[test]
    fn slices_sizes_and_edit_list() {
        let tmp = std::env::temp_dir().join(format!("studio-mp4-{}.partial", std::process::id()));
        let mut m = Mp4::open(&tmp, &probe(), 30., -1. / 30.).unwrap().unwrap();
        assert!(m.write(&[0, 0, 0, 1, 1, 128]).is_err());
        assert!(m.write(&[0, 0, 0, 1, 5]).is_err());
        m.write(&[0, 0, 0, 1, 5, 128, 0, 0, 0, 1, 5, 32, 1])
            .unwrap();
        m.write(&[0, 0, 0, 1, 1, 128]).unwrap();
        m.finish().unwrap();
        let samples = crate::benchmark::samples(&tmp).unwrap();
        let b = std::fs::read(&tmp).unwrap();
        std::fs::remove_file(tmp).unwrap();
        assert_eq!(samples, 2);
        let payload = MEDIA as usize;
        assert_eq!(&b[payload - 8..payload], &35_u64.to_be_bytes());
        assert_eq!(
            &b[payload..payload + 13],
            &[0, 0, 0, 2, 5, 128, 0, 0, 0, 3, 5, 32, 1]
        );
        let edit = memchr::memmem::find(&b, b"elst").unwrap() + 12;
        assert_eq!(&b[edit..edit + 8], &1_000u64.to_be_bytes());
        assert_eq!(&b[edit + 8..edit + 16], &1_000u64.to_be_bytes());
        assert!(m.finish().is_err());
    }
}
