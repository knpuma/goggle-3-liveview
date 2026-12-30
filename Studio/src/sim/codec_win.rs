//! SimView on Windows. The sender thread owns all COM objects. Prefer an
//! asynchronous hardware H.264 transform and fall back to the synchronous
//! Microsoft transform if an adapter cannot accept this feed or stalls.
use super::{Fault, egui};
use crate::media::nv12;
use std::{
    mem::ManuallyDrop,
    ptr::null_mut,
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::E_FAIL,
        Media::MediaFoundation::*,
        System::{Com::*, Variant::VARIANT},
    },
    core::{GUID, Interface, Result as Win},
};

const W: usize = 1920;
const H: usize = 1080;
const MAX_PACKET: usize = 8 << 20;
const AUD: &[u8] = &[0, 0, 1, 9, 240];
const START: &[u8] = &[0, 0, 0, 1];

pub struct Surface {
    pub bgra: Vec<u8>,
}
impl Surface {
    pub fn pattern(tick: u32) -> Result<Self, Fault> {
        // Scroll a diagonal ramp, with alternating hues for visual checks.
        let mut ramp = Vec::with_capacity((W + H / 2) * 4);
        for x in 0..W + H / 2 {
            let y = 35 + ((x / 9 + tick as usize) % 180) as u8;
            let col = ((x / 240) % 8) as u8;
            let [r, g, b] = nv12::rgb(y, 74 + 15 * col, 180 - 12 * col);
            ramp.extend_from_slice(&[b, g, r, 255]);
        }
        let mut bgra = Vec::with_capacity(W * H * 4);
        for row in 0..H {
            let start = (row / 2) * 4;
            bgra.extend_from_slice(&ramp[start..start + W * 4]);
        }
        Ok(Self { bgra })
    }

    pub fn preview(&self) -> Option<egui::ColorImage> {
        if self.bgra.len() != W * H * 4 {
            return None;
        }
        let mut pixels = Vec::with_capacity(W * H / 16);
        for row in self.bgra.chunks_exact(W * 4).step_by(4) {
            pixels.extend(
                row.chunks_exact(16)
                    .map(|p| egui::Color32::from_rgb(p[2], p[1], p[0])),
            );
        }
        Some(egui::ColorImage {
            size: [W / 4, H / 4],
            pixels,
        })
    }
}

struct Runtime;
impl Runtime {
    fn new() -> Win<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
            if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_FULL) {
                CoUninitialize();
                return Err(e);
            }
        }
        Ok(Self)
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

fn media(format: GUID, fps: u32) -> Win<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &format)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, ((W as u64) << 32) | H as u64)?;
        t.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1)?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_YUV_MATRIX, 1)?;
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, 2)?;
        Ok(t)
    }
}

fn tune(transform: &IMFTransform, fps: Option<u32>) {
    // Driver-specific controls are optional; the negotiated media types
    // and successful output determine whether a backend can actually run.
    unsafe {
        if let Ok(attrs) = transform.GetAttributes() {
            let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);
        }
        if let Ok(codec) = transform.cast::<ICodecAPI>() {
            let set = |key: GUID, value: VARIANT| {
                let _ = codec.SetValue(&key, &value);
            };
            set(CODECAPI_AVLowLatencyMode, true.into());
            if let Some(rate) = fps {
                set(CODECAPI_AVEncCommonLowLatency, true.into());
                set(CODECAPI_AVEncCommonRealTime, true.into());
                set(CODECAPI_AVEncCommonQualityVsSpeed, 10u32.into());
                set(CODECAPI_AVEncMPVDefaultBPictureCount, 0u32.into());
                set(CODECAPI_AVEncMPVGOPSize, rate.into());
            }
        }
    }
}

struct Locked<'a>(&'a IMFMediaBuffer);
impl Drop for Locked<'_> {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Unlock();
        }
    }
}
fn input(size: usize, pts: i64, duration: i64, fill: impl FnOnce(&mut [u8])) -> Win<IMFSample> {
    unsafe {
        let buf = MFCreateAlignedMemoryBuffer(size as u32, 63)?;
        let mut ptr = null_mut();
        let mut cap = 0;
        buf.Lock(&mut ptr, Some(&mut cap), None)?;
        {
            let _guard = Locked(&buf);
            if ptr.is_null() || (cap as usize) < size {
                return Err(E_FAIL.into());
            }
            // The new buffer is private and locked for this complete write.
            fill(std::slice::from_raw_parts_mut(ptr, size));
        }
        buf.SetCurrentLength(size as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buf)?;
        sample.SetSampleTime(pts)?;
        sample.SetSampleDuration(duration)?;
        Ok(sample)
    }
}

fn read_output(t: &IMFTransform, id: u32) -> Win<Option<IMFSample>> {
    unsafe {
        let info = t.GetOutputStreamInfo(id)?;
        let supplied = info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                as u32
            != 0;
        let sample = if supplied {
            None
        } else {
            if info.cbSize > 32 << 20 {
                return Err(E_FAIL.into());
            }
            let sample = MFCreateSample()?;
            let buffer = MFCreateAlignedMemoryBuffer(info.cbSize.max(nv12::SIZE as u32), 63)?;
            sample.AddBuffer(&buffer)?;
            Some(sample)
        };
        let mut slot = MFT_OUTPUT_DATA_BUFFER {
            dwStreamID: id,
            pSample: ManuallyDrop::new(sample),
            ..Default::default()
        };
        let result = t.ProcessOutput(0, std::slice::from_mut(&mut slot), &mut 0);
        // windows-rs represents both COM fields as ManuallyDrop. Release
        // them on every return path, including stream renegotiation.
        let output = ManuallyDrop::take(&mut slot.pSample);
        drop(ManuallyDrop::take(&mut slot.pEvents));
        match result {
            Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => Ok(None),
            Err(e) => Err(e),
            Ok(()) if slot.dwStatus & 0x300 == MFT_OUTPUT_DATA_BUFFER_NO_SAMPLE.0 as u32 => {
                Ok(None)
            }
            Ok(()) => Ok(output),
        }
    }
}

fn devices() -> Win<Vec<IMFActivate>> {
    unsafe {
        let mut items = null_mut();
        let mut count = 0;
        let kind = |guid_subtype| MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: guid_subtype,
        };
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            Some(&kind(MFVideoFormat_NV12)),
            Some(&kind(MFVideoFormat_H264)),
            &mut items,
            &mut count,
        )?;
        let mut out = Vec::new();
        if !items.is_null() {
            for activation in std::slice::from_raw_parts_mut(items, count as usize) {
                if let Some(a) = activation.take() {
                    out.push(a);
                }
            }
            CoTaskMemFree(Some(items.cast()));
        }
        Ok(out)
    }
}

struct Transform {
    t: IMFTransform,
    events: Option<IMFMediaEventGenerator>,
    input: u32,
    output: u32,
    needed: u32,
    ready: u32,
    last_output: Instant,
    activation: Option<IMFActivate>,
}
impl Transform {
    fn new(hardware: Option<&IMFActivate>, fps: u32, bitrate: u32) -> Win<Self> {
        unsafe {
            let t: IMFTransform = match hardware {
                Some(a) => a.ActivateObject()?,
                None => CoCreateInstance(&CLSID_MSH264EncoderMFT, None, CLSCTX_INPROC_SERVER)?,
            };
            let events = if hardware.is_some() {
                t.GetAttributes()?
                    .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
                Some(t.cast::<IMFMediaEventGenerator>()?)
            } else {
                None
            };
            tune(&t, Some(fps));
            let (mut inputs, mut outputs) = ([0], [0]);
            if t.GetStreamIDs(&mut inputs, &mut outputs).is_err() {
                inputs = [0];
                outputs = [0];
            }
            let (input, output) = (inputs[0], outputs[0]);
            let compressed = media(MFVideoFormat_H264, fps)?;
            compressed.SetUINT32(&MF_MT_AVG_BITRATE, bitrate)?;
            compressed.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            let raw = media(MFVideoFormat_NV12, fps)?;
            raw.SetUINT32(&MF_MT_DEFAULT_STRIDE, W as u32)?;
            raw.SetUINT32(&MF_MT_SAMPLE_SIZE, nv12::SIZE as u32)?;
            raw.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
            // The Microsoft H.264 encoder requires output negotiation first.
            t.SetOutputType(output, &compressed, 0)?;
            t.SetInputType(input, &raw, 0)?;
            t.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            t.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                t,
                events,
                input,
                output,
                needed: 0,
                ready: 0,
                last_output: Instant::now(),
                activation: hardware.cloned(),
            })
        }
    }

    fn poll(&mut self) -> Win<()> {
        let Some(events) = &self.events else {
            return Ok(());
        };
        unsafe {
            for _ in 0..64 {
                let ev = match events.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
                    Err(e) if e.code() == MF_E_NO_EVENTS_AVAILABLE => break,
                    other => other?,
                };
                ev.GetStatus()?.ok()?;
                let kind = ev.GetType()?;
                if kind == METransformNeedInput.0 as u32 {
                    self.needed = self.needed.saturating_add(1)
                } else if kind == METransformHaveOutput.0 as u32 {
                    self.ready = self.ready.saturating_add(1)
                } else if kind == MEError.0 as u32 {
                    return Err(E_FAIL.into());
                }
            }
        }
        Ok(())
    }

    fn send(&mut self, frame: &Surface, pts: i64, period: i64) -> Win<bool> {
        self.poll()?;
        if self.events.is_some() {
            if self.last_output.elapsed() > Duration::from_secs(2) {
                return Err(E_FAIL.into());
            }
            if self.needed == 0 {
                return Ok(false);
            }
        }
        let sample = input(nv12::SIZE, pts, period, |bytes| {
            let (y, uv) = bytes.split_at_mut(W * H);
            nv12::planes::<W>(&frame.bgra, y, uv);
        })?;
        match unsafe { self.t.ProcessInput(self.input, &sample, 0) } {
            Err(e) if e.code() == MF_E_NOTACCEPTING => Ok(false),
            Err(e) => Err(e),
            Ok(()) => {
                self.needed = self.needed.saturating_sub(1);
                Ok(true)
            }
        }
    }

    fn receive(&mut self) -> Win<Option<IMFSample>> {
        self.poll()?;
        if self.events.is_some() && self.ready == 0 {
            return Ok(None);
        }
        self.ready = self.ready.saturating_sub(1);
        let sample = read_output(&self.t, self.output)?;
        if sample.is_some() {
            self.last_output = Instant::now();
        }
        Ok(sample)
    }

    fn header(&self) -> Win<Vec<u8>> {
        unsafe {
            let t = self.t.GetOutputCurrentType(self.output)?;
            let size = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER)?;
            if size > 65536 {
                return Err(E_FAIL.into());
            }
            let mut out = vec![0; size as usize];
            t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut out, None)?;
            Ok(out)
        }
    }
}
impl Drop for Transform {
    fn drop(&mut self) {
        unsafe {
            let _ = self.t.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            let _ = self.t.ProcessMessage(MFT_MESSAGE_NOTIFY_END_STREAMING, 0);
            if let Some(a) = &self.activation {
                let _ = a.ShutdownObject();
            }
        }
    }
}

// Windows encoders normally provide Annex B, but some hardware MFTs use
// length-prefixed NALs plus an AVCDecoderConfigurationRecord.
fn nals(mut data: &[u8], prefix: usize, mut visit: impl FnMut(&[u8])) -> Win<()> {
    if data.is_empty() || data.len() > MAX_PACKET {
        return Err(E_FAIL.into());
    }
    let start = |b: &[u8]| memchr::memmem::find(b, &[0, 0, 1]);
    if let Some(first) = start(data).filter(|&i| data[..i].iter().all(|&b| b == 0)) {
        data = &data[first + 3..];
        loop {
            let at = start(data);
            let mut nal = &data[..at.unwrap_or(data.len())];
            while nal.last() == Some(&0) {
                nal = &nal[..nal.len() - 1];
            }
            if nal.is_empty() || nal[0] & 0x80 != 0 {
                return Err(E_FAIL.into());
            }
            visit(nal);
            if let Some(i) = at {
                data = &data[i + 3..]
            } else {
                break;
            }
        }
    } else {
        while !data.is_empty() {
            if !(1..=4).contains(&prefix) || data.len() < prefix {
                return Err(E_FAIL.into());
            }
            let length = data[..prefix]
                .iter()
                .fold(0usize, |n, &b| (n << 8) | b as usize);
            data = &data[prefix..];
            if length == 0 || length > data.len() || data[0] & 0x80 != 0 {
                return Err(E_FAIL.into());
            }
            visit(&data[..length]);
            data = &data[length..];
        }
    }
    Ok(())
}

#[derive(Default)]
struct Headers {
    sps: Vec<u8>,
    pps: Vec<u8>,
    prefix: usize,
}
impl Headers {
    fn remember(&mut self, nal: &[u8]) {
        let dst = match nal[0] & 31 {
            7 => &mut self.sps,
            8 => &mut self.pps,
            _ => return,
        };
        dst.clear();
        dst.extend_from_slice(nal);
    }
    fn parse(&mut self, h: &[u8]) -> Win<()> {
        if h.first() != Some(&1) {
            return nals(h, 4, |p| self.remember(p));
        }
        if h.len() < 7 {
            return Err(E_FAIL.into());
        }
        self.prefix = 1 + (h[4] as usize & 3);
        let mut rest = &h[5..];
        for mask in [31u8, 255] {
            let count = rest.first().ok_or(E_FAIL)? & mask;
            rest = &rest[1..];
            for _ in 0..count {
                if rest.len() < 2 {
                    return Err(E_FAIL.into());
                }
                let len = u16::from_be_bytes([rest[0], rest[1]]) as usize;
                rest = &rest[2..];
                if len == 0 || len > rest.len() {
                    return Err(E_FAIL.into());
                }
                self.remember(&rest[..len]);
                rest = &rest[len..];
            }
        }
        Ok(())
    }
    fn packet(&mut self, data: &[u8]) -> Win<(Vec<u8>, bool)> {
        let prefix = if self.prefix == 0 { 4 } else { self.prefix };
        let (mut key, mut picture) = (false, false);
        nals(data, prefix, |nal| {
            self.remember(nal);
            let kind = nal[0] & 31;
            key |= kind == 5;
            picture |= matches!(kind, 1..=5);
        })?;
        if !picture || (key && (self.sps.is_empty() || self.pps.is_empty())) {
            return Err(E_FAIL.into());
        }
        let mut out = Vec::with_capacity(data.len() + self.sps.len() + self.pps.len() + 32);
        out.extend_from_slice(AUD);
        if key {
            for p in [&self.sps, &self.pps] {
                out.extend_from_slice(START);
                out.extend_from_slice(p);
            }
        }
        nals(data, prefix, |nal| {
            if !matches!(nal[0] & 31, 7..=9) {
                out.extend_from_slice(&[0, 0, 1]);
                out.extend_from_slice(nal);
            }
        })?;
        if out.len() > MAX_PACKET {
            return Err(E_FAIL.into());
        }
        Ok((out, key))
    }
}

pub struct Sample {
    data: Vec<u8>,
    key: bool,
    pts: i64,
    duration: i64,
    fps: u32,
}
pub fn unit(sample: &Sample, _raw: &mut Vec<u8>, out: &mut Vec<u8>) -> Result<bool, Fault> {
    out.clear();
    out.extend_from_slice(&sample.data);
    Ok(sample.key)
}

fn codec_error(error: windows::core::Error) -> Fault {
    #[cfg(test)]
    eprintln!("Media Foundation error {error:?}");
    #[cfg(not(test))]
    let _ = error;
    Fault::Encoder
}

pub struct Encoder {
    backend: Transform,
    headers: Headers,
    fps: u32,
    bitrate: u32,
    duration: i64,
    last_pts: i64,
    started: bool,
    _runtime: Runtime,
}
impl Encoder {
    pub fn new(fps: i32, bitrate: i32) -> Result<Self, Fault> {
        if !(1..=240).contains(&fps) || bitrate <= 0 {
            return Err(Fault::Encoder);
        }
        let runtime = Runtime::new().map_err(codec_error)?;
        let (fps, bitrate) = (fps as u32, bitrate as u32);
        let hw = devices()
            .unwrap_or_default()
            .into_iter()
            .find_map(|device| match Transform::new(Some(&device), fps, bitrate) {
                Ok(t) => Some(t),
                Err(_) => {
                    unsafe {
                        let _ = device.ShutdownObject();
                    }
                    None
                }
            });
        let backend = match hw {
            Some(t) => t,
            None => Transform::new(None, fps, bitrate).map_err(codec_error)?,
        };
        Ok(Self {
            backend,
            headers: Headers::default(),
            fps,
            bitrate,
            duration: 10_000_000 / fps as i64,
            last_pts: -1,
            started: false,
            _runtime: runtime,
        })
    }
    fn fallback(&mut self) -> Result<(), Fault> {
        if self.backend.events.is_none() {
            return Err(Fault::Encoder);
        }
        self.backend = Transform::new(None, self.fps, self.bitrate).map_err(codec_error)?;
        self.headers = Headers::default();
        self.started = false;
        Ok(())
    }
    pub fn submit(&mut self, frame: &Surface, us: i64) -> Result<bool, Fault> {
        if frame.bgra.len() != W * H * 4 || us < 0 {
            return Err(Fault::Source);
        }
        let pts = us.checked_mul(10).ok_or(Fault::Encoder)?;
        match self.backend.send(frame, pts, self.duration) {
            Ok(accepted) => Ok(accepted),
            Err(error) => {
                codec_error(error);
                self.fallback()?;
                self.backend
                    .send(frame, pts, self.duration)
                    .map_err(codec_error)
            }
        }
    }
    fn take(&mut self) -> Win<Option<Sample>> {
        let Some(sample) = self.backend.receive()? else {
            return Ok(None);
        };
        if !self.started {
            if let Ok(header) = self.backend.header() {
                let _ = self.headers.parse(&header);
            }
        }
        unsafe {
            let buf = sample.ConvertToContiguousBuffer()?;
            let mut ptr = null_mut();
            let (mut cap, mut size) = (0, 0);
            buf.Lock(&mut ptr, Some(&mut cap), Some(&mut size))?;
            let _guard = Locked(&buf);
            if ptr.is_null() || size == 0 || size > cap || size as usize > MAX_PACKET {
                return Err(E_FAIL.into());
            }
            let (data, key) = self
                .headers
                .packet(std::slice::from_raw_parts(ptr, size as usize))?;
            if !self.started && !key {
                return Err(E_FAIL.into());
            }
            self.started = true;
            let pts = sample
                .GetSampleTime()
                .unwrap_or(self.last_pts + self.duration)
                .max(self.last_pts + 1);
            self.last_pts = pts;
            Ok(Some(Sample {
                data,
                key,
                pts,
                duration: self.duration,
                fps: self.fps,
            }))
        }
    }
    pub fn next(&mut self) -> Result<Option<Sample>, Fault> {
        match self.take() {
            Ok(s) => Ok(s),
            Err(error) => {
                codec_error(error);
                self.fallback()?;
                Ok(None)
            }
        }
    }
}

pub struct Decoder {
    transform: Option<IMFTransform>,
    count: u64,
    submitted: u64,
    _runtime: Option<Runtime>,
}
impl Decoder {
    pub fn new() -> Self {
        Self {
            transform: None,
            count: 0,
            submitted: 0,
            _runtime: None,
        }
    }
    pub fn decoded(&self) -> u64 {
        self.count
    }
    fn output_type(t: &IMFTransform) -> Win<()> {
        unsafe {
            for index in 0..32 {
                let ty = t.GetOutputAvailableType(0, index)?;
                if ty.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    return t.SetOutputType(0, &ty, 0);
                }
            }
        }
        Err(E_FAIL.into())
    }
    fn setup(&mut self, fps: u32) -> Win<()> {
        let runtime = Runtime::new()?;
        unsafe {
            let t: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)?;
            tune(&t, None);
            t.SetInputType(0, &media(MFVideoFormat_H264, fps)?, 0)?;
            Self::output_type(&t)?;
            t.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            t.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            self.transform = Some(t);
            self._runtime = Some(runtime);
            Ok(())
        }
    }
    fn accept(&mut self, frame: &Sample) -> Win<()> {
        if self.transform.is_none() {
            self.setup(frame.fps)?;
        }
        let t = self.transform.as_ref().ok_or(E_FAIL)?;
        let sample = input(frame.data.len(), frame.pts, frame.duration, |dst| {
            dst.copy_from_slice(&frame.data)
        })?;
        unsafe {
            if frame.key {
                sample.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            }
            t.ProcessInput(0, &sample, 0)?;
        }
        self.submitted += 1;
        for _ in 0..32 {
            match read_output(t, 0) {
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => Self::output_type(t)?,
                Err(e) => return Err(e),
                Ok(Some(decoded)) => {
                    if unsafe { decoded.GetTotalLength()? } < nv12::SIZE as u32 {
                        return Err(E_FAIL.into());
                    }
                    self.count += 1;
                }
                Ok(None) => {
                    if self.submitted.saturating_sub(self.count) > 16 {
                        return Err(E_FAIL.into());
                    }
                    return Ok(());
                }
            }
        }
        Err(E_FAIL.into())
    }
    pub fn decode(&mut self, sample: &Sample) -> Result<(), Fault> {
        self.accept(sample).map_err(codec_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn eyepiece_access_units() {
        // Mix 3/4-byte start codes and an upstream AUD. Each IDR must
        // include exactly one copy of the active parameter sets.
        let mut h = Headers::default();
        let data = [
            0, 0, 1, 9, 240, 0, 0, 0, 1, 103, 23, 0, 0, 1, 104, 98, 0, 0, 1, 101, 111,
        ];
        let (first, key) = h.packet(&data).unwrap();
        assert!(key);
        assert_eq!(
            first,
            [
                0, 0, 1, 9, 240, 0, 0, 0, 1, 103, 23, 0, 0, 0, 1, 104, 98, 0, 0, 1, 101, 111
            ]
        );
        assert_eq!(h.packet(&[0, 0, 1, 101, 111]).unwrap().0, first);
        let (p, key) = h.packet(&[0, 0, 1, 65, 41]).unwrap();
        assert!(!key);
        assert_eq!(p, [0, 0, 1, 9, 240, 0, 0, 1, 65, 41]);
        let mut avcc = Headers::default();
        avcc.parse(&[1, 100, 0, 42, 255, 225, 0, 2, 103, 23, 1, 0, 2, 104, 98])
            .unwrap();
        assert_eq!(avcc.packet(&[0, 0, 0, 2, 101, 111]).unwrap().0, first);
        for bad in [
            &[][..],
            &[0, 0, 1],
            &[0, 0, 0, 8, 101],
            &[0, 0, 1, 103, 12],
            &[0, 0, 1, 101, 111],
        ] {
            assert!(Headers::default().packet(bad).is_err());
        }
    }

    #[test]
    fn hardware_roundtrip() {
        let mut encoder = Encoder::new(60, 40_000_000).unwrap();
        let mut decoder = Decoder::new();
        let mut file =
            std::env::var_os("FPV_SIM_TEST_DUMP").map(|path| std::fs::File::create(path).unwrap());
        let mut accepted = 0;
        let mut sent = 0;
        let (mut raw, mut packet) = (Vec::new(), Vec::new());
        let deadline = Instant::now() + Duration::from_secs(8);
        while decoder.decoded() < 12 && Instant::now() < deadline {
            let frame = Surface::pattern(accepted).unwrap();
            if accepted == 0 {
                assert_eq!(frame.preview().unwrap().pixels.len(), 480 * 270);
            }
            if encoder.submit(&frame, accepted as i64 * 16667).unwrap() {
                accepted += 1;
            }
            while let Some(sample) = encoder.next().unwrap() {
                let key = unit(&sample, &mut raw, &mut packet).unwrap();
                if sent == 0 {
                    assert!(key);
                    assert!(packet.starts_with(&[0, 0, 1, 9, 240, 0, 0, 0, 1]));
                    let mut types = Vec::new();
                    nals(&packet, 4, |p| types.push(p[0] & 31)).unwrap();
                    assert!(types.starts_with(&[9, 7, 8]));
                    assert!(types.contains(&5));
                }
                if let Some(f) = &mut file {
                    use std::io::Write;
                    f.write_all(&packet).unwrap();
                }
                decoder.decode(&sample).unwrap();
                sent += 1;
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        println!(
            "SimView H.264 hardware={} accepted={accepted} sent={sent} decoded={}",
            encoder.backend.events.is_some(),
            decoder.decoded()
        );
        assert!(decoder.decoded() >= 12);
    }
}
