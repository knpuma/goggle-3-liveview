//! Media Foundation capture and encoding. COM pointers own one reference each.
//! Slot numbers follow mfobjects.h, mfidl.h and mfreadwrite.h (64-bit ABI).
use super::*;
use std::{ffi::c_void, os::windows::ffi::OsStrExt, ptr::null_mut, thread, time::Duration};

type Ptr = *mut c_void;
const NIL: Ptr = null_mut();
#[derive(Clone, Copy, PartialEq, Eq, Default)]
#[repr(C, align(4))]
struct Guid([u8; 16]);
const fn guid(n: u128) -> Guid {
    let a = n.to_be_bytes();
    Guid([
        a[3], a[2], a[1], a[0], a[5], a[4], a[7], a[6], a[8], a[9], a[10], a[11], a[12], a[13],
        a[14], a[15],
    ])
}
const SOURCE_TYPE: Guid = guid(0xc60ac5fe_252a_478f_a0ef_bc8fa5f7cad3);
const VIDEO_CAPTURE: Guid = guid(0x8ac3587a_4ae7_42d8_99e0_0a6013eef90f);
const FRIENDLY_NAME: Guid = guid(0x60d0e559_52f8_4fa2_bbce_acdb34a8ec01);
const SYMBOLIC_LINK: Guid = guid(0x58f0aad8_22bf_4f8a_bb3d_d2c4978c6e2f);
const ADVANCED_PROCESSING: Guid = guid(0x0f81da2c_b537_4672_a8b2_a681b17307a3);
const LOW_LATENCY: Guid = guid(0x9c27891a_ed7a_40e1_88e8_b22727a024ee);
const RGB32: Guid = guid(0x00000016_0000_0010_8000_00aa00389b71);
const MJPEG: Guid = guid(0x47504a4d_0000_0010_8000_00aa00389b71);
const ENABLE_HARDWARE_TRANSFORMS: Guid = guid(0xa634a91c_822b_41b9_a494_4de4643612b0);
const MAJOR_TYPE: Guid = guid(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
const SUBTYPE: Guid = guid(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
const VIDEO: Guid = guid(0x73646976_0000_0010_8000_00aa00389b71);
const NV12_FORMAT: Guid = guid(0x3231564e_0000_0010_8000_00aa00389b71);
const H264: Guid = guid(0x34363248_0000_0010_8000_00aa00389b71);
const HEVC: Guid = guid(0x43564548_0000_0010_8000_00aa00389b71);
const FRAME_SIZE: Guid = guid(0x1652c33d_d6b2_4012_b834_72030849a37d);
const FRAME_RATE: Guid = guid(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
const PIXEL_ASPECT_RATIO: Guid = guid(0xc6376a1e_8d0a_4027_be45_6d9a0ad39bb6);
const INTERLACE: Guid = guid(0xe2724bb8_e676_4806_b4b2_a8d6efb44ccd);
const AVERAGE_BITRATE: Guid = guid(0x20332624_fb0d_4d9e_bd0d_cbf6786c102e);
const DEFAULT_STRIDE: Guid = guid(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
const VIDEO_PROFILE: Guid = guid(0xad76a80b_2d5c_4e0b_b375_64e520137036);
const MATRIX: Guid = guid(0x3e23d450_2c75_4d25_a00e_b91670d12327);
const PRIMARIES: Guid = guid(0xdbfbe4d7_0740_4ee0_8192_850ab0e21935);
const TRANSFER_FUNCTION: Guid = guid(0x5fb0fce9_be5c_4935_a811_ec838f8eed93);
const NOMINAL_RANGE: Guid = guid(0xc21b8ee5_b956_4071_8daf_325edf5cab11);
const BUFFER_2D: Guid = guid(0x33ae5ea6_4316_436f_8ddd_d73d22f829ec);
const FIRST_VIDEO: u32 = 0xffff_fffc;
const ALL_STREAMS: u32 = 0xffff_fffe;
#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: Ptr, flags: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(ptr: Ptr);
}
#[link(name = "mfplat")]
unsafe extern "system" {
    fn MFStartup(version: u32, flags: u32) -> i32;
    fn MFShutdown() -> i32;
    fn MFCreateAttributes(out: *mut Ptr, n: u32) -> i32;
    fn MFCreateMediaType(out: *mut Ptr) -> i32;
    fn MFCreateMemoryBuffer(n: u32, out: *mut Ptr) -> i32;
    fn MFCreateSample(out: *mut Ptr) -> i32;
}
#[link(name = "mfreadwrite")]
unsafe extern "system" {
    fn MFCreateSinkWriterFromURL(url: *const u16, stream: Ptr, options: Ptr, out: *mut Ptr) -> i32;
    fn MFCreateSourceReaderFromMediaSource(source: Ptr, options: Ptr, out: *mut Ptr) -> i32;
}
#[link(name = "mf")]
unsafe extern "system" {
    fn MFEnumDeviceSources(attrs: Ptr, list: *mut *mut Ptr, count: *mut u32) -> i32;
    fn MFCreateDeviceSource(attrs: Ptr, out: *mut Ptr) -> i32;
}

fn check(hr: i32) -> Res<()> {
    if hr < 0 {
        Err(format!("Media Foundation 0x{hr:08X}"))
    } else {
        Ok(())
    }
}
struct Runtime;
impl Runtime {
    fn start() -> Res<Self> {
        unsafe {
            check(CoInitializeEx(NIL, 0))?;
            if let Err(e) = check(MFStartup(0x20070, 0)) {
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
            MFShutdown();
            CoUninitialize();
        }
    }
}

macro_rules! call {
    ($obj:expr, $slot:literal $(, $arg:expr => $ty:ty)*) => {{
        let ptr:Ptr=$obj;
        let vtable=*(ptr as *const *const Ptr);
        let method:unsafe extern "system" fn(Ptr,$($ty),*)->i32=std::mem::transmute(*vtable.add($slot));
        method(ptr,$($arg),*)
    }};
}
struct Com(Ptr);
impl Com {
    fn new(create: impl FnOnce(*mut Ptr) -> i32) -> Res<Self> {
        let mut p = NIL;
        check(create(&mut p))?;
        if p.is_null() {
            return Err("Missing media object".into());
        }
        Ok(Self(p))
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe {
            let table = *(self.0 as *const *const Ptr);
            let release: unsafe extern "system" fn(Ptr) -> u32 = std::mem::transmute(*table.add(2));
            release(self.0);
        }
    }
}
// Only IMFAttributes and interfaces inheriting IMFAttributes use these methods.
struct Attr(Com);
impl Attr {
    fn ptr(&self) -> Ptr {
        self.0.0
    }
    fn new() -> Res<Self> {
        Ok(Self(Com::new(|p| unsafe { MFCreateAttributes(p, 3) })?))
    }
    fn video(subtype: Guid, w: u32, h: u32) -> Res<Self> {
        let a = Self(Com::new(|p| unsafe { MFCreateMediaType(p) })?);
        a.guid(MAJOR_TYPE, VIDEO)?;
        a.guid(SUBTYPE, subtype)?;
        a.set_pair(FRAME_SIZE, w, h)?;
        a.set(INTERLACE, 2)?;
        Ok(a)
    }
    fn stream(subtype: Guid, fps: u32) -> Res<Self> {
        let a = Self::video(subtype, W as u32, H as u32)?;
        a.set_pair(FRAME_RATE, fps, 1)?;
        a.set_pair(PIXEL_ASPECT_RATIO, 1, 1)?;
        a.set(MATRIX, 1)?;
        a.set(PRIMARIES, 2)?;
        a.set(TRANSFER_FUNCTION, 5)?;
        a.set(NOMINAL_RANGE, 2)?;
        Ok(a)
    }
    fn set(&self, key: Guid, v: u32) -> Res<()> {
        unsafe { check(call!(self.ptr(),21,&key=>*const Guid,v=>u32)) }
    }
    fn set_pair(&self, key: Guid, hi: u32, lo: u32) -> Res<()> {
        unsafe {
            check(call!(self.ptr(),22,&key=>*const Guid,(u64::from(hi)<<32)|u64::from(lo)=>u64))
        }
    }
    fn guid(&self, key: Guid, v: Guid) -> Res<()> {
        unsafe { check(call!(self.ptr(),24,&key=>*const Guid,&v=>*const Guid)) }
    }
    fn pair(&self, key: Guid) -> (u32, u32) {
        let mut v = 0u64;
        if unsafe { call!(self.ptr(),8,&key=>*const Guid,&mut v=>*mut u64) } < 0 {
            return (0, 0);
        }
        ((v >> 32) as u32, v as u32)
    }
    fn subtype(&self) -> Res<Guid> {
        let mut v = Guid::default();
        unsafe {
            check(call!(self.ptr(),10,&SUBTYPE=>*const Guid,&mut v=>*mut Guid))?;
        }
        Ok(v)
    }
    fn text(&self, key: Guid) -> Res<String> {
        let mut buf = null_mut();
        let mut len = 0u32;
        unsafe {
            check(
                call!(self.ptr(),13,&key=>*const Guid,&mut buf=>*mut *mut u16,&mut len=>*mut u32),
            )?;
            if buf.is_null() {
                return Err("Missing camera name".into());
            }
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(buf, len as usize));
            CoTaskMemFree(buf.cast());
            Ok(s)
        }
    }
}
#[path = "win_gpu.rs"]
mod gpu;
pub(crate) use gpu::display_adapter;

static ENCODERS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static LAST_ENCODER: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub fn encoder_status() -> String {
    let Ok(mut names) = ENCODERS.lock().map(|list| list.clone()) else {
        return String::new();
    };
    if names.is_empty() {
        return LAST_ENCODER.lock().map(|s| s.clone()).unwrap_or_default();
    }
    names.sort();
    names.dedup();
    names.join(" / ")
}

struct Label(String);
impl Label {
    fn new(name: String) -> Self {
        if let Ok(mut active) = ENCODERS.lock() {
            active.push(name.clone());
        }
        Self(name)
    }
    fn cpu_input(&mut self) {
        if self.0.ends_with(" · CPU") {
            return;
        }
        if let Ok(mut active) = ENCODERS.lock() {
            if let Some(item) = active.iter_mut().find(|s| **s == self.0) {
                self.0.push_str(" · CPU");
                item.clone_from(&self.0);
            }
        }
    }
}
impl Drop for Label {
    fn drop(&mut self) {
        if let Ok(mut active) = ENCODERS.lock() {
            if let Some(i) = active.iter().position(|s| s == &self.0) {
                active.swap_remove(i);
            }
        }
        if let Ok(mut last) = LAST_ENCODER.lock() {
            last.clone_from(&self.0);
        }
    }
}

// Use a direct write-only lock on pooled NV12 surfaces. A normal
// IMFMediaBuffer lock may stage the entire image twice to hide row padding.
fn fill_pooled(sample: &Com, video: &Video<'_>) -> Res<()> {
    let buf = gpu::buffer(sample)?;
    let surface = buf.query(BUFFER_2D)?;
    let mut first = null_mut();
    let mut base = null_mut();
    let mut pitch = 0i32;
    let mut len = 0u32;
    unsafe {
        check(
            call!(surface.0,10,2=>u32,&mut first=>*mut *mut u8,&mut pitch=>*mut i32,&mut base=>*mut *mut u8,&mut len=>*mut u32),
        )?;
        let _unlock = Unlock(&surface);
        if base.is_null()
            || base != first
            || pitch < W as i32
            || pitch as usize * (H + H / 2) != len as usize
        {
            return Err("Unexpected pooled NV12 plane layout".into());
        }
        let pixels = std::slice::from_raw_parts_mut(first, len as usize);
        let pitch = pitch as usize;
        let (y, uv) = pixels.split_at_mut(pitch * H);
        nv12::write(video.borrowed(), y, pitch, uv, pitch);
    }
    unsafe { check(call!(buf.0,6,nv12::SIZE as u32=>u32)) }
}

impl<'a> Video<'a> {
    fn borrowed(&self) -> Video<'a> {
        match self {
            Video::Single(bytes) => Video::Single(bytes),
            Video::Grid(frames) => Video::Grid(frames),
        }
    }
}

pub struct Writer {
    sink: Com,
    stream: u32,
    duration: i64,
    pending: Option<(Com, i64)>,
    gpu: Option<gpu::Gpu>,
    system: Option<gpu::Pool>,
    label: Label,
    // COM and MF shutdown must be the last operation on the writer thread.
    _runtime: Runtime,
}
impl Writer {
    pub fn new(path: &Path, hevc: bool, bitrate: u32, fps: u32, _bgra: bool) -> Res<Self> {
        let runtime = Runtime::start()?;
        let url: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        if url[..url.len() - 1].contains(&0) {
            return Err("Invalid MP4 path".into());
        }
        let codec = if hevc { HEVC } else { H264 };
        let configure = |adapter: Option<&gpu::Adapter>, hw: u32| -> Res<_> {
            let options = Attr::new()?;
            options.set(ENABLE_HARDWARE_TRANSFORMS, hw)?;
            let input = Attr::stream(NV12_FORMAT, fps)?;
            input.set(DEFAULT_STRIDE, W as _)?;
            let gpu = adapter
                .map(|a| gpu::Gpu::new(a, &input, &options, fps))
                .transpose()?;
            let sink = Com::new(|p| unsafe {
                MFCreateSinkWriterFromURL(url.as_ptr(), NIL, options.ptr(), p)
            })?;
            let output = Attr::stream(codec, fps)?;
            output.set(AVERAGE_BITRATE, bitrate)?;
            output.set(VIDEO_PROFILE, if hevc { 1 } else { 100 })?;
            let mut stream = 0u32;
            unsafe {
                check(call!(sink.0,3,output.ptr()=>Ptr,&mut stream=>*mut u32))?;
                check(call!(sink.0,4,stream=>u32,input.ptr()=>Ptr,NIL=>Ptr))?;
            }
            let encoder = gpu::identify(&sink, stream, adapter);
            if adapter.is_some() && !encoder.as_ref().is_some_and(|e| e.aware) {
                return Err("Encoder does not accept D3D11 textures".into());
            }
            unsafe {
                check(call!(sink.0, 5))?;
            }
            let mode = if hw == 0 {
                "CPU"
            } else if encoder.as_ref().is_some_and(|e| e.hardware) {
                "HW"
            } else {
                "Auto"
            };
            let name = encoder
                .as_ref()
                .map(|e| e.name.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| adapter.map_or("Media Foundation", |a| a.vendor));
            let label = Label::new(format!(
                "{} · {} · {}{}",
                name,
                if hevc { "HEVC" } else { "H.264" },
                mode,
                if gpu.is_some() { " · D3D11" } else { "" }
            ));
            let system = if gpu.is_none() {
                gpu::Pool::system(&input)
            } else {
                None
            };
            Ok((sink, stream, gpu, system, label))
        };
        // MF creates/truncates the output for each fresh writer. A saturated
        // encoder can fall back to another adapter or to system-memory samples.
        let (sink, stream, gpu, system, label) = match gpu::adapters(codec)
            .iter()
            .find_map(|a| configure(Some(a), 1).ok())
        {
            Some(writer) => writer,
            None => configure(None, 1).or_else(|_| configure(None, 0))?,
        };
        Ok(Self {
            sink,
            stream,
            duration: 10_000_000 / i64::from(fps),
            pending: None,
            gpu,
            system,
            label,
            _runtime: runtime,
        })
    }
    // Source frames can arrive at 25, 30 or 60 Hz. Keep just one NV12
    // sample so each duration ends exactly at the next presentation time.
    fn submit(&mut self, next: Option<i64>) -> Res<()> {
        let Some((sample, start)) = self.pending.take() else {
            return Ok(());
        };
        let duration = next.map_or(self.duration, |pts| pts - start);
        unsafe {
            check(call!(sample.0,38,duration=>i64))?;
            check(call!(self.sink.0,6,self.stream=>u32,sample.0=>Ptr))
        }
    }
    fn system_sample(&mut self, video: &Video<'_>) -> Res<Com> {
        const N: usize = nv12::SIZE;
        if let Some(sample) = self.system.as_ref().and_then(|pool| pool.next().ok()) {
            if fill_pooled(&sample, video).is_ok() {
                return Ok(sample);
            }
            // Some MF implementations expose only contiguous memory.
            self.system = None;
        }
        unsafe {
            let buf = Com::new(|p| MFCreateMemoryBuffer(N as u32, p))?;
            let mut data = null_mut();
            let mut len = 0u32;
            check(call!(buf.0,3,&mut data=>*mut *mut u8,&mut len=>*mut u32,null_mut()=>*mut u32))?;
            {
                let _guard = Unlock(&buf);
                if data.is_null() || len < N as u32 {
                    return Err("Invalid NV12 buffer".into());
                }
                let out = std::slice::from_raw_parts_mut(data, N);
                let (y, uv) = out.split_at_mut(W * H);
                nv12::write(video.borrowed(), y, W, uv, W);
            }
            check(call!(buf.0,6,N as u32=>u32))?;
            let sample = Com::new(|p| MFCreateSample(p))?;
            check(call!(sample.0,42,buf.0=>Ptr))?;
            Ok(sample)
        }
    }
    pub(super) fn push(&mut self, video: Video<'_>, ms: i64) -> Res<()> {
        self.submit(Some(ms * 10_000))?;
        let sample = if let Some((sample, full_gpu)) =
            self.gpu.as_mut().and_then(|g| g.encode(&video).ok())
        {
            if !full_gpu {
                self.label.cpu_input();
            }
            sample
        } else {
            if self.gpu.is_some() {
                self.label.cpu_input();
            }
            self.system_sample(&video)?
        };
        unsafe {
            check(call!(sample.0,36,ms*10_000=>i64))?;
        }
        self.pending = Some((sample, ms * 10_000));
        Ok(())
    }
    pub fn finish(mut self) -> Res<()> {
        self.submit(None)?;
        unsafe { check(call!(self.sink.0, 11)) }
    }
}
struct Unlock<'a>(&'a Com);
impl Drop for Unlock<'_> {
    fn drop(&mut self) {
        unsafe {
            call!(self.0.0, 4);
        }
    }
}

fn selection() -> Res<Attr> {
    let a = Attr::new()?;
    a.guid(SOURCE_TYPE, VIDEO_CAPTURE)?;
    Ok(a)
}
pub fn devices() -> Res<Vec<(String, String)>> {
    let _runtime = Runtime::start()?;
    let attrs = selection()?;
    let mut list = null_mut();
    let mut count = 0u32;
    let mut result = Vec::new();
    unsafe {
        check(MFEnumDeviceSources(attrs.ptr(), &mut list, &mut count))?;
        if !list.is_null() {
            for i in 0..count {
                let ptr = *list.add(i as usize);
                if ptr.is_null() {
                    continue;
                }
                let a = Attr(Com(ptr));
                if let Ok(id) = a.text(SYMBOLIC_LINK) {
                    result.push((id, a.text(FRIENDLY_NAME).unwrap_or_default()));
                }
            }
            CoTaskMemFree(list.cast());
        }
    }
    Ok(result)
}

struct Format {
    layout: Layout,
    pitch: isize,
}
impl Format {
    fn current(reader: &Com) -> Res<Self> {
        let desc = Attr(Com::new(|p| unsafe {
            call!(reader.0,6,FIRST_VIDEO=>u32,p=>*mut Ptr)
        })?);
        if desc.subtype()? != RGB32 {
            return Err("Expected RGB32".into());
        }
        let (w, h) = desc.pair(FRAME_SIZE);
        let (x, y) = desc.pair(PIXEL_ASPECT_RATIO);
        let ratio = if x == 0 || y == 0 {
            0.
        } else {
            f64::from(w) * f64::from(x) / (f64::from(h) * f64::from(y))
        };
        let layout = Layout::new(w as _, h as _, ratio)?;
        let mut pitch = 0u32;
        let hr = unsafe { call!(desc.ptr(),7,&DEFAULT_STRIDE=>*const Guid,&mut pitch=>*mut u32) };
        let pitch = if hr < 0 || pitch == 0 {
            -(w as isize) * 4
        } else {
            pitch as i32 as isize
        };
        Ok(Self { layout, pitch })
    }
    fn configure(reader: &Com, stop: &AtomicBool) -> Res<Self> {
        let mut modes = Vec::new();
        for index in 0..1024u32 {
            if stop.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            let mut raw = NIL;
            let hr = unsafe { call!(reader.0,5,FIRST_VIDEO=>u32,index=>u32,&mut raw=>*mut Ptr) };
            if hr as u32 == 0xc00d36b9 {
                break;
            }
            check(hr)?;
            if raw.is_null() {
                continue;
            }
            let media = Attr(Com(raw));
            let (w, h) = media.pair(FRAME_SIZE);
            if !(1..=8192).contains(&w) || !(1..=4320).contains(&h) {
                continue;
            }
            let (rate, scale) = media.pair(FRAME_RATE);
            let fps = (rate.saturating_mul(1000)).checked_div(scale).unwrap_or(0);
            let compressed = media.subtype()? == MJPEG;
            // Keep live rates, prioritizing native MJPEG when dimensions
            // and frame rate tie, to conserve bandwidth on shared USB hubs.
            let score = (
                fps >= 24000,
                w <= 1920 && h <= 1080,
                w >= 1280 && h >= 720,
                fps.min(60_000),
                fps <= 61_000,
                w * h,
                compressed,
            );
            modes.push((score, w, h, media));
        }
        modes.sort_by_key(|m| std::cmp::Reverse(m.0));
        for (_, w, h, mode) in modes {
            if stop.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            let set =
                |a: &Attr| unsafe { call!(reader.0,7,FIRST_VIDEO=>u32,NIL=>Ptr,a.ptr()=>Ptr) >= 0 };
            if set(&mode) && set(&Attr::video(RGB32, w, h)?) {
                if let Ok(format) = Self::current(reader) {
                    return Ok(format);
                }
            }
        }
        Err("No compatible UVC capture mode".into())
    }
    fn pixels(&self, sample: &Com, reuse: Option<Vec<u8>>) -> Res<Vec<u8>> {
        unsafe {
            let buf = Com::new(|p| call!(sample.0,41,p=>*mut Ptr))?;
            let mut base = null_mut();
            let mut size = 0u32;
            let two_d = Com::new(|p| call!(buf.0,0,&BUFFER_2D=>*const Guid,p=>*mut Ptr));
            // IMF2DBuffer2 exposes the real stride including device padding.
            // Both interfaces unlock at slot 4, even on malformed frames.
            let (offset, pitch, _unlock) = if let Ok(ref d) = two_d {
                let mut first = null_mut();
                let mut stride = 0i32;
                check(
                    call!(d.0,10,1=>u32,&mut first=>*mut *mut u8,&mut stride=>*mut i32,&mut base=>*mut *mut u8,&mut size=>*mut u32),
                )?;
                (
                    (first as usize).wrapping_sub(base as usize),
                    stride as isize,
                    Unlock(d),
                )
            } else {
                check(
                    call!(buf.0,3,&mut base=>*mut *mut u8,null_mut()=>*mut u32,&mut size=>*mut u32),
                )?;
                let start = if self.pitch < 0 {
                    (self.layout.h - 1) * self.pitch.unsigned_abs()
                } else {
                    0
                };
                (start, self.pitch, Unlock(&buf))
            };
            if base.is_null() {
                return Err("UVC returned no pixels".into());
            }
            self.layout.fill(
                std::slice::from_raw_parts(base, size as usize),
                offset,
                pitch,
                reuse,
            )
        }
    }
}

struct Source(Com);
impl Drop for Source {
    fn drop(&mut self) {
        unsafe {
            call!(self.0.0, 12);
        }
    }
}

pub fn capture(
    id: &str,
    mut frame: impl FnMut(Vec<u8>) -> Option<Vec<u8>> + Send + 'static,
    stop: Arc<AtomicBool>,
) -> Res<()> {
    let _runtime = Runtime::start()?;
    let attrs = selection()?;
    let wide: Vec<u16> = id.encode_utf16().chain([0]).collect();
    unsafe {
        check(call!(attrs.ptr(),25,&SYMBOLIC_LINK=>*const Guid,wide.as_ptr()=>*const u16))?;
    }
    let source = Source(Com::new(|p| unsafe {
        MFCreateDeviceSource(attrs.ptr(), p)
    })?);
    let options = Attr::new()?;
    options.set(ADVANCED_PROCESSING, 1)?;
    options.set(LOW_LATENCY, 1)?;
    let reader =
        Com::new(|p| unsafe { MFCreateSourceReaderFromMediaSource(source.0.0, options.ptr(), p) })?;
    unsafe {
        check(call!(reader.0,4,ALL_STREAMS=>u32,0=>i32))?;
        check(call!(reader.0,4,FIRST_VIDEO=>u32,1=>i32))?;
    }
    let mut format = Format::configure(&reader, &stop)?;
    let mut reuse = None;
    // A disconnected device can block ReadSample indefinitely. Shutdown on
    // another MTA thread interrupts the wait. The scoped worker cannot outlive
    // source or MFStartup, and a disconnected channel cannot stop another.
    let result = thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let raw = source.0.0 as usize;
        let cancel = stop.clone();
        scope.spawn(move || {
            if unsafe { CoInitializeEx(NIL, 0) } < 0 {
                return;
            }
            while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(75))
            {
                if cancel.load(Ordering::Acquire) {
                    unsafe {
                        call!(raw as Ptr, 12);
                    }
                    break;
                }
            }
            unsafe {
                CoUninitialize();
            }
        });
        let _done = tx;
        while !stop.load(Ordering::Acquire) {
            let mut sample = NIL;
            let mut flags = 0u32;
            let hr = unsafe {
                call!(reader.0,9,FIRST_VIDEO=>u32,0=>u32,null_mut()=>*mut u32,&mut flags=>*mut u32,null_mut()=>*mut i64,&mut sample=>*mut Ptr)
            };
            let sample = (!sample.is_null()).then(|| Com(sample));
            check(hr)?;
            if flags & 3 != 0 {
                return Err("USB video capture stopped".into());
            }
            if flags & 0x20 != 0 {
                format = Format::current(&reader)?;
            }
            if let Some(sample) = sample {
                let pixels = format.pixels(&sample, reuse.take())?;
                drop(sample);
                reuse = frame(pixels);
            }
        }
        Ok(())
    });
    if stop.load(Ordering::Acquire) {
        Ok(())
    } else {
        result
    }
}
