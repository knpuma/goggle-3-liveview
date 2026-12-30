//! Objective-C ABI for AVFoundation. All objects stay on the creating thread.
//! Metal setup transfers its objects to the recorder. AV capture uses a serial delegate.
use super::*;
use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    ptr::null_mut,
    sync::{Mutex, OnceLock},
    thread,
    time::{Duration, Instant},
};
type Id = *mut c_void;
const NIL: Id = null_mut();
#[repr(C)]
#[derive(Clone, Copy)]
struct Time {
    value: i64,
    scale: i32,
    flags: u32,
    epoch: i64,
}
fn time(ms: i64) -> Time {
    Time {
        value: ms,
        scale: 1000,
        flags: 1,
        epoch: 0,
    }
}
#[repr(C)]
struct Size {
    w: f64,
    h: f64,
}
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {
    static AVMediaTypeVideo: Id;
    static AVFileTypeMPEG4: Id;
    static AVVideoCodecKey: Id;
    static AVVideoCodecTypeH264: Id;
    static AVVideoCodecTypeHEVC: Id;
    static AVVideoWidthKey: Id;
    static AVVideoHeightKey: Id;
    static AVVideoCompressionPropertiesKey: Id;
    static AVVideoEncoderSpecificationKey: Id;
    static AVVideoAverageBitRateKey: Id;
    static AVVideoMaxKeyFrameIntervalDurationKey: Id;
    static AVVideoExpectedSourceFrameRateKey: Id;
    static AVVideoAllowFrameReorderingKey: Id;
    static AVVideoColorPropertiesKey: Id;
    static AVVideoColorPrimariesKey: Id;
    static AVVideoColorPrimaries_ITU_R_709_2: Id;
    static AVVideoTransferFunctionKey: Id;
    static AVVideoTransferFunction_ITU_R_709_2: Id;
    static AVVideoYCbCrMatrixKey: Id;
    static AVVideoYCbCrMatrix_ITU_R_709_2: Id;
    static AVCaptureDeviceTypeExternal: Id;
    static AVCaptureSessionPreset1280x720: Id;
}
#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    static kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder: Id;
    fn VTCopySupportedPropertyDictionaryForEncoder(
        width: i32,
        height: i32,
        codec: u32,
        spec: Id,
        encoder: *mut Id,
        properties: *mut Id,
    ) -> i32;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: Id;
    static kCVPixelBufferWidthKey: Id;
    static kCVPixelBufferHeightKey: Id;
    static kCVPixelBufferIOSurfacePropertiesKey: Id;
    static kCVPixelBufferMetalCompatibilityKey: Id;
    fn CVPixelBufferPoolCreatePixelBuffer(allocator: Id, pool: Id, pixel: *mut Id) -> i32;
    fn CVPixelBufferLockBaseAddress(pixel: Id, flags: usize) -> i32;
    fn CVPixelBufferUnlockBaseAddress(pixel: Id, flags: usize) -> i32;
    fn CVPixelBufferGetBytesPerRow(pixel: Id) -> usize;
    fn CVPixelBufferGetWidth(pixel: Id) -> usize;
    fn CVPixelBufferGetHeight(pixel: Id) -> usize;
    fn CVPixelBufferGetPixelFormatType(pixel: Id) -> u32;
    fn CVPixelBufferGetBaseAddress(pixel: Id) -> *mut u8;
    fn CVPixelBufferGetDataSize(pixel: Id) -> usize;
    fn CVPixelBufferGetPlaneCount(pixel: Id) -> usize;
    fn CVPixelBufferGetBaseAddressOfPlane(pixel: Id, plane: usize) -> *mut u8;
    fn CVPixelBufferGetBytesPerRowOfPlane(pixel: Id, plane: usize) -> usize;
    fn CVPixelBufferGetHeightOfPlane(pixel: Id, plane: usize) -> usize;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetImageBuffer(sample: Id) -> Id;
    fn CMSampleBufferGetFormatDescription(sample: Id) -> Id;
    fn CMVideoFormatDescriptionGetPresentationDimensions(
        format: Id,
        aspect: bool,
        aperture: bool,
    ) -> Size;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(obj: *const std::ffi::c_void);
}
#[link(name = "objc")]
#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn objc_msgSend();
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_autoreleasePoolPush() -> Id;
    fn objc_autoreleasePoolPop(p: Id);
    fn objc_allocateClassPair(parent: Id, name: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(class: Id);
    fn class_addMethod(
        class: Id,
        sel: Id,
        imp: extern "C" fn(Id, Id, Id, Id, Id),
        types: *const c_char,
    ) -> bool;
    fn objc_getProtocol(name: *const c_char) -> Id;
    fn class_addProtocol(class: Id, protocol: Id) -> bool;
    fn dispatch_queue_create(label: *const c_char, attr: Id) -> Id;
    fn dispatch_release(queue: Id);
    fn dispatch_sync_f(queue: Id, context: Id, work: extern "C" fn(Id));
    static _NSConcreteGlobalBlock: u8;
}
const NV12: u32 = u32::from_be_bytes(*b"420v");
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
macro_rules! class {
    ($name:literal) => {
        objc_getClass(concat!($name, "\0").as_ptr().cast())
    };
}
// Use fixed argument types (not varargs), including for arm64 struct arguments.
macro_rules! msg {
    ($obj:expr, $selector:literal $(, $arg:expr => $ty:ty)* ; $ret:ty) => {{
        let send:unsafe extern "C" fn(Id,Id,$($ty),*)->$ret=std::mem::transmute(objc_msgSend as *const ());
        send($obj,sel_registerName(concat!($selector,"\0").as_ptr().cast()),$($arg),*)
    }};
    ($obj:expr, $selector:literal $(, $arg:expr => $ty:ty)*) => {msg!($obj,$selector $(,$arg => $ty)* ;Id)};
}
#[path = "macmetal.rs"]
mod metal;
struct Pool(Id);
impl Pool {
    fn new() -> Self {
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) }
    }
}
struct Owned(Id);
impl Owned {
    fn retain(id: Id) -> Res<Self> {
        if id.is_null() {
            return Err("AVFoundation object unavailable".into());
        }
        Ok(Self(unsafe { msg!(id, "retain") }))
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        let _pool = Pool::new();
        unsafe { msg!(self.0,"release";()) }
    }
}
struct Pixel(Id);
impl Drop for Pixel {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) }
    }
}
struct Lock(Id, usize);
impl Lock {
    fn new(pixel: Id, flags: usize) -> Res<Self> {
        if pixel.is_null()
            || unsafe {
                CVPixelBufferGetPixelFormatType(pixel) != BGRA
                    || CVPixelBufferLockBaseAddress(pixel, flags) != 0
            }
        {
            return Err("Cannot access BGRA pixels".into());
        }
        Ok(Self(pixel, flags))
    }
}
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            CVPixelBufferUnlockBaseAddress(self.0, self.1);
        }
    }
}
unsafe fn text(obj: Id) -> String {
    unsafe {
        let p = msg!(obj,"UTF8String";*const c_char);
        if p.is_null() {
            String::new()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}
fn number(n: u32) -> Id {
    unsafe { msg!(class!("NSNumber"),"numberWithUnsignedInt:",n=>u32) }
}
fn dict(pairs: &[(Id, Id)]) -> Id {
    unsafe {
        let d = msg!(class!("NSMutableDictionary"), "dictionary");
        for &(k, v) in pairs {
            msg!(d,"setObject:forKey:",v=>Id,k=>Id;());
        }
        d
    }
}
fn error(writer: Id) -> String {
    let s = unsafe { text(msg!(msg!(writer, "error"), "localizedDescription")) };
    if s.is_empty() {
        "MP4 writer failed".to_owned()
    } else {
        s
    }
}

// Stateless completion blocks are process-lifetime objects. Only poll public
// framework state on the worker, never wait on the main dispatch queue.
#[repr(C)]
struct Descriptor(usize, usize);
#[repr(C)]
struct Block {
    isa: *const u8,
    flags: u32,
    reserved: u32,
    invoke: *const (),
    descriptor: &'static Descriptor,
}
unsafe impl Sync for Block {}
impl Block {
    const fn new(invoke: *const ()) -> Self {
        Self {
            isa: &raw const _NSConcreteGlobalBlock,
            flags: 1 << 28,
            reserved: 0,
            invoke,
            descriptor: &Descriptor(0, std::mem::size_of::<Block>()),
        }
    }
}
extern "C" fn done(_: Id) {}
extern "C" fn permission(_: Id, _: i8) {}
static FINISHED: Block = Block::new(done as *const ());
static PERMISSION: Block = Block::new(permission as *const ());

#[derive(Clone, Copy)]
struct Backend {
    hardware: bool,
    hevc: bool,
    metal: bool,
}
static LAST: Mutex<Option<Backend>> = Mutex::new(None);

pub fn encoder_status() -> String {
    let Some(backend) = *LAST.lock().unwrap() else {
        return String::new();
    };
    let codec = if backend.hevc { "HEVC" } else { "H.264" };
    let hardware = if backend.hardware { "HW" } else { "Auto" };
    let metal = if backend.metal { " · Metal" } else { "" };
    format!("VideoToolbox · {codec} · {hardware}{metal}")
}

pub struct Writer {
    grid: metal::GridRenderer,
    backend: Backend,
    started: bool,
    writer: Owned,
    input: Owned,
    adaptor: Owned,
    closing: bool,
}
impl Writer {
    pub fn new(path: &Path, hevc: bool, bitrate: u32, fps: u32, bgra: bool) -> Res<Self> {
        let _pool = Pool::new();
        // Confirm that the requested resolution and codec have a hardware
        // encoder. A busy encoder or an unsupported Mac must still be able
        // to use AVFoundation's automatic selection.
        let spec = unsafe {
            dict(&[(
                kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
                msg!(class!("NSNumber"),"numberWithBool:",1=>i8),
            )])
        };
        let codec = u32::from_be_bytes(if hevc { *b"hvc1" } else { *b"avc1" });
        let mut encoder = NIL;
        let available = unsafe {
            VTCopySupportedPropertyDictionaryForEncoder(
                W as i32,
                H as i32,
                codec,
                spec,
                &mut encoder,
                null_mut(),
            ) == 0
        };
        if !encoder.is_null() {
            unsafe {
                CFRelease(encoder);
            }
        }
        if available {
            match Self::open(path, hevc, bitrate, fps, bgra, spec) {
                Ok(writer) => return Ok(writer),
                Err(err) if path.exists() => return Err(err),
                Err(_) => (),
            }
        }
        Self::open(path, hevc, bitrate, fps, bgra, NIL)
    }
    fn open(path: &Path, hevc: bool, bitrate: u32, fps: u32, bgra: bool, spec: Id) -> Res<Self> {
        let name = CString::new(path.as_os_str().as_encoded_bytes()).map_err(|e| e.to_string())?;
        unsafe {
            let url = msg!(class!("NSURL"),"fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:",name.as_ptr()=>*const c_char,0=>i8,NIL=>Id);
            let mut err = NIL;
            let w = msg!(class!("AVAssetWriter"),"assetWriterWithURL:fileType:error:",url=>Id,AVFileTypeMPEG4=>Id,&mut err=>*mut Id);
            if w.is_null() {
                return Err(text(msg!(err, "localizedDescription")));
            }
            let writer = Owned::retain(w)?;
            let settings = dict(&[
                (
                    AVVideoCodecKey,
                    if hevc {
                        AVVideoCodecTypeHEVC
                    } else {
                        AVVideoCodecTypeH264
                    },
                ),
                (AVVideoWidthKey, number(W as _)),
                (
                    AVVideoColorPropertiesKey,
                    dict(&[
                        (AVVideoColorPrimariesKey, AVVideoColorPrimaries_ITU_R_709_2),
                        (
                            AVVideoTransferFunctionKey,
                            AVVideoTransferFunction_ITU_R_709_2,
                        ),
                        (AVVideoYCbCrMatrixKey, AVVideoYCbCrMatrix_ITU_R_709_2),
                    ]),
                ),
                (AVVideoHeightKey, number(H as _)),
                (
                    AVVideoCompressionPropertiesKey,
                    dict(&[
                        (AVVideoAverageBitRateKey, number(bitrate)),
                        (AVVideoMaxKeyFrameIntervalDurationKey, number(2)),
                        (AVVideoExpectedSourceFrameRateKey, number(fps)),
                        (
                            AVVideoAllowFrameReorderingKey,
                            msg!(class!("NSNumber"),"numberWithBool:",0=>i8),
                        ),
                    ]),
                ),
            ]);
            if !spec.is_null() {
                msg!(settings, "setObject:forKey:",spec=>Id,AVVideoEncoderSpecificationKey=>Id;());
            }
            if msg!(w,"canApplyOutputSettings:forMediaType:",settings=>Id,AVMediaTypeVideo=>Id;i8)
                == 0
            {
                return Err("Recording codec unavailable".into());
            }
            let input = Owned::retain(
                msg!(class!("AVAssetWriterInput"),"assetWriterInputWithMediaType:outputSettings:",AVMediaTypeVideo=>Id,settings=>Id),
            )?;
            msg!(input.0,"setExpectsMediaDataInRealTime:",1=>i8;());
            let attrs = dict(&[
                (
                    kCVPixelBufferPixelFormatTypeKey,
                    number(if bgra { BGRA } else { NV12 }),
                ),
                (kCVPixelBufferWidthKey, number(W as _)),
                (kCVPixelBufferHeightKey, number(H as _)),
                (kCVPixelBufferIOSurfacePropertiesKey, dict(&[])),
            ]);
            if !bgra {
                msg!(attrs,"setObject:forKey:",msg!(class!("NSNumber"),"numberWithBool:",1=>i8)=>Id,
                    kCVPixelBufferMetalCompatibilityKey=>Id;());
            }
            let adaptor = Owned::retain(
                msg!(class!("AVAssetWriterInputPixelBufferAdaptor"),"assetWriterInputPixelBufferAdaptorWithAssetWriterInput:sourcePixelBufferAttributes:",input.0=>Id,attrs=>Id),
            )?;
            if msg!(w,"canAddInput:",input.0=>Id;i8) == 0 {
                return Err("Cannot add MP4 video stream".into());
            }
            msg!(w,"addInput:",input.0=>Id;());
            if msg!(w,"startWriting";i8) == 0 {
                return Err(error(w));
            }
            msg!(w,"startSessionAtSourceTime:",time(0)=>Time;());
            Ok(Self {
                grid: Default::default(),
                backend: Backend {
                    hardware: !spec.is_null(),
                    hevc,
                    metal: false,
                },
                started: false,
                writer,
                input,
                adaptor,
                closing: false,
            })
        }
    }
    pub(super) fn push(&mut self, video: Video<'_>, ms: i64) -> Res<()> {
        let _pool = Pool::new();
        unsafe {
            let start = Instant::now();
            while msg!(self.input.0,"isReadyForMoreMediaData";i8) == 0 {
                if msg!(self.writer.0,"status";isize) != 1 {
                    return Err(error(self.writer.0));
                }
                if start.elapsed() > Duration::from_secs(3) {
                    return Err("MP4 encoder timed out".into());
                }
                thread::sleep(Duration::from_millis(1));
            }
            let pool = msg!(self.adaptor.0, "pixelBufferPool");
            let mut buf = NIL;
            if pool.is_null()
                || CVPixelBufferPoolCreatePixelBuffer(NIL, pool, &mut buf) != 0
                || buf.is_null()
            {
                return Err("No encoder buffer".into());
            }
            let pixel = Pixel(buf);
            let metal = matches!(&video, Video::Grid(frames) if CVPixelBufferGetPixelFormatType(buf) == NV12
                && CVPixelBufferGetWidth(buf) == W && CVPixelBufferGetHeight(buf) == H
                && CVPixelBufferGetPlaneCount(buf) == 2 && self.grid.draw(frames,buf));
            if !metal {
                if CVPixelBufferGetPixelFormatType(buf) == BGRA {
                    let Video::Single(bgra) = video else {
                        return Err("Expected single camera".into());
                    };
                    if bgra.len() != BYTES {
                        return Err("Camera format changed".into());
                    }
                    let _lock = Lock::new(buf, 0)?;
                    let dest = CVPixelBufferGetBaseAddress(buf);
                    let pitch = CVPixelBufferGetBytesPerRow(buf);
                    if dest.is_null()
                        || CVPixelBufferGetWidth(buf) != W
                        || CVPixelBufferGetHeight(buf) != H
                        || pitch < W * 4
                        || pitch > CVPixelBufferGetDataSize(buf) / H
                    {
                        return Err("Invalid encoder buffer".into());
                    }
                    if pitch == W * 4 {
                        std::ptr::copy_nonoverlapping(bgra.as_ptr(), dest, BYTES);
                    } else {
                        for (y, row) in bgra.chunks_exact(W * 4).enumerate() {
                            std::ptr::copy_nonoverlapping(row.as_ptr(), dest.add(y * pitch), W * 4);
                        }
                    }
                } else {
                    if CVPixelBufferGetPixelFormatType(buf) != NV12
                        || CVPixelBufferGetWidth(buf) != W
                        || CVPixelBufferGetHeight(buf) != H
                        || CVPixelBufferGetPlaneCount(buf) != 2
                        || CVPixelBufferLockBaseAddress(buf, 0) != 0
                    {
                        return Err("Invalid encoder buffer".into());
                    }
                    let _lock = Lock(buf, 0);
                    let plane = |index: usize, height: usize| -> Res<(*mut u8, usize)> {
                        let ptr = CVPixelBufferGetBaseAddressOfPlane(buf, index);
                        let stride = CVPixelBufferGetBytesPerRowOfPlane(buf, index);
                        if ptr.is_null()
                            || stride < W
                            || stride > isize::MAX as usize / height
                            || CVPixelBufferGetHeightOfPlane(buf, index) != height
                        {
                            return Err("Invalid encoder plane".into());
                        }
                        Ok((ptr, stride))
                    };
                    let (y, ys) = plane(0, H)?;
                    let (uv, us) = plane(1, H / 2)?;
                    // Core Video supplies distinct Y and UV planes under the write lock.
                    nv12::write(
                        video,
                        std::slice::from_raw_parts_mut(y, ys * H),
                        ys,
                        std::slice::from_raw_parts_mut(uv, us * (H / 2)),
                        us,
                    );
                }
            }
            if msg!(self.adaptor.0,"appendPixelBuffer:withPresentationTime:",pixel.0=>Id,time(ms)=>Time;i8)
                == 0
            {
                return Err(error(self.writer.0));
            }
            if !self.started || metal != self.backend.metal {
                self.started = true;
                self.backend.metal = metal;
                *LAST.lock().unwrap() = Some(self.backend);
            }
        }
        Ok(())
    }
    pub fn finish(mut self) -> Res<()> {
        let _pool = Pool::new();
        unsafe {
            let w = self.writer.0;
            if msg!(w,"status";isize) != 1 {
                return Err(error(w));
            }
            msg!(self.input.0,"markAsFinished";());
            self.closing = true;
            msg!(w,"finishWritingWithCompletionHandler:",&FINISHED=>*const Block;());
            let start = Instant::now();
            while msg!(w,"status";isize) == 1 {
                if start.elapsed() > Duration::from_secs(30) {
                    return Err("MP4 finalization timed out".into());
                }
                thread::sleep(Duration::from_millis(5));
            }
            if msg!(w,"status";isize) != 2 {
                return Err(error(w));
            }
        }
        Ok(())
    }
}
impl Drop for Writer {
    fn drop(&mut self) {
        let _pool = Pool::new();
        unsafe {
            if !self.closing && msg!(self.writer.0,"status";isize) == 1 {
                msg!(self.writer.0,"cancelWriting";());
            }
        }
    }
}

unsafe fn external() -> Vec<(String, Id)> {
    unsafe {
        let kinds = msg!(class!("NSArray"),"arrayWithObject:",AVCaptureDeviceTypeExternal=>Id);
        let discovery = msg!(class!("AVCaptureDeviceDiscoverySession"),"discoverySessionWithDeviceTypes:mediaType:position:",kinds=>Id,AVMediaTypeVideo=>Id,0=>isize);
        let devices = msg!(discovery, "devices");
        let mut found = Vec::new();
        for index in 0..msg!(devices,"count";usize) {
            let d = msg!(devices,"objectAtIndex:",index=>usize);
            if msg!(d,"isConnected";i8) != 0 && msg!(d,"isContinuityCamera";i8) == 0 {
                found.push((text(msg!(d, "uniqueID")), d));
            }
        }
        found
    }
}
pub fn devices() -> Res<Vec<(String, String)>> {
    let _pool = Pool::new();
    unsafe {
        Ok(external()
            .into_iter()
            .map(|(id, d)| (id, text(msg!(d, "localizedName"))))
            .collect())
    }
}
// Look up an Arc instead of storing an unowned pointer in the Objective-C
// object. Late deliveries after teardown can never touch the next channel.
struct Delivery {
    callback: Box<dyn FnMut(Vec<u8>) -> Option<Vec<u8>> + Send>,
    layout: Option<Layout>,
    reuse: Option<Vec<u8>>,
    error: Option<String>,
    last: Instant,
}
type Channel = Arc<Mutex<Delivery>>;
fn channels() -> &'static Mutex<HashMap<usize, Channel>> {
    static CHANNELS: OnceLock<Mutex<HashMap<usize, Channel>>> = OnceLock::new();
    CHANNELS.get_or_init(Default::default)
}
// The standard UVC capture preset is 1280×720. Expanding pairs of pixels
// into triplets removes the per-pixel lookup and copies both identical
// output rows while the input is hot. Keep the general PAL/NTSC path for
// all other geometries, including non-square pixels.
fn capture_pixels(
    layout: &Layout,
    src: &[u8],
    pitch: usize,
    reuse: Option<Vec<u8>>,
) -> Res<Vec<u8>> {
    if (layout.w, layout.h, layout.ow, layout.oh) != (1280, 720, W, H)
        || pitch < 1280 * 4
        || pitch > src.len() / 720
    {
        return layout.fill(src, 0, pitch as isize, reuse);
    }
    let mut out = reuse
        .filter(|v| v.len() == BYTES)
        .unwrap_or_else(|| vec![0; BYTES]);
    let expand = |input: &[u8], output: &mut [u8]| {
        for (pair, triple) in input[..1280 * 4]
            .chunks_exact(8)
            .zip(output.chunks_exact_mut(12))
        {
            // Some capture devices supply BGRX. Make both pixels opaque.
            let opaque = (u64::from_le_bytes(pair.try_into().unwrap()) | 0xff00_0000_ff00_0000)
                .to_le_bytes();
            triple[..4].copy_from_slice(&opaque[..4]);
            triple[4..].copy_from_slice(&opaque);
        }
    };
    for (pair, triple) in src
        .chunks_exact(pitch * 2)
        .zip(out.chunks_exact_mut(W * 4 * 3))
    {
        let (first, rest) = triple.split_at_mut(W * 4);
        expand(pair, first);
        let (middle, last) = rest.split_at_mut(W * 4);
        middle.copy_from_slice(first);
        expand(&pair[pitch..], last);
    }
    Ok(out)
}

#[test]
fn padded_720p_frames_match_the_general_scaler() {
    let pitch = 1280 * 4 + 32;
    let src: Vec<u8> = (0..720 * pitch).map(|p| ((p >> 8) ^ p) as u8).collect();
    let layout = Layout::new(1280, 720, 16. / 9.).unwrap();
    let mut reused = vec![0x31; BYTES];
    let start = reused.as_ptr();
    reused = capture_pixels(&layout, &src, pitch, Some(reused)).unwrap();
    assert_eq!(start, reused.as_ptr());
    let expected = layout.fill(&src, 0, pitch as isize, None).unwrap();
    assert!(reused == expected);
    assert!(capture_pixels(&layout, &src[..719 * pitch], pitch, None).is_err());
    let other = Layout::new(1280, 720, 4. / 3.).unwrap();
    assert!(
        capture_pixels(&other, &src, pitch, None).unwrap()
            == other.fill(&src, 0, pitch as isize, None).unwrap()
    );
}

impl Delivery {
    unsafe fn deliver(&mut self, sample: Id) -> Res<()> {
        unsafe {
            let pixel = CMSampleBufferGetImageBuffer(sample);
            if pixel.is_null() {
                return Ok(());
            }
            let format = CMSampleBufferGetFormatDescription(sample);
            let aspect = if !format.is_null() {
                let size = CMVideoFormatDescriptionGetPresentationDimensions(format, true, false);
                if size.h > 0. { size.w / size.h } else { 0. }
            } else {
                0.
            };
            let w = CVPixelBufferGetWidth(pixel);
            let h = CVPixelBufferGetHeight(pixel);
            if self
                .layout
                .as_ref()
                .is_none_or(|l| (l.w, l.h, l.aspect) != (w, h, aspect))
            {
                self.layout = Some(Layout::new(w, h, aspect)?);
            }
            let frame = {
                let _lock = Lock::new(pixel, 1)?;
                let base = CVPixelBufferGetBaseAddress(pixel);
                let pitch = CVPixelBufferGetBytesPerRow(pixel);
                let len = CVPixelBufferGetDataSize(pixel);
                if base.is_null() || len > isize::MAX as usize || pitch > isize::MAX as usize {
                    return Err("Invalid UVC buffer".into());
                }
                capture_pixels(
                    self.layout.as_ref().unwrap(),
                    std::slice::from_raw_parts(base, len),
                    pitch,
                    self.reuse.take(),
                )?
            };
            self.reuse = (self.callback)(frame);
            self.last = Instant::now();
            Ok(())
        }
    }
}
extern "C" fn on_sample(delegate: Id, _sel: Id, _output: Id, sample: Id, _connection: Id) {
    let _ = std::panic::catch_unwind(|| {
        let Some(channel) = channels()
            .lock()
            .unwrap()
            .get(&(delegate as usize))
            .cloned()
        else {
            return;
        };
        let Ok(mut delivery) = channel.lock() else {
            return;
        };
        if delivery.error.is_none() {
            delivery.error = unsafe { delivery.deliver(sample) }.err();
        }
    });
}
fn delegate_class() -> Id {
    static CLASS: OnceLock<usize> = OnceLock::new();
    *CLASS.get_or_init(|| unsafe {
        let cls = objc_allocateClassPair(class!("NSObject"), c"FPVStudioUVCSink".as_ptr(), 0);
        if cls.is_null() {
            return 0;
        }
        let protocol = objc_getProtocol(c"AVCaptureVideoDataOutputSampleBufferDelegate".as_ptr());
        if !protocol.is_null() {
            class_addProtocol(cls, protocol);
        }
        let sel = sel_registerName(c"captureOutput:didOutputSampleBuffer:fromConnection:".as_ptr());
        if !class_addMethod(cls, sel, on_sample, c"v@:@@@".as_ptr()) {
            return 0;
        }
        objc_registerClassPair(cls);
        cls as usize
    }) as Id
}

pub fn capture(
    id: &str,
    frame: impl FnMut(Vec<u8>) -> Option<Vec<u8>> + Send + 'static,
    stop: Arc<AtomicBool>,
) -> Res<()> {
    let _pool = Pool::new();
    unsafe {
        // Check the device before requesting access. Listing never activates it.
        let camera = external()
            .into_iter()
            .find(|(key, _)| key == id)
            .ok_or("UVC device unavailable")?
            .1;
        let authorization = || msg!(class!("AVCaptureDevice"),"authorizationStatusForMediaType:",AVMediaTypeVideo=>Id;isize);
        if authorization() == 0 {
            msg!(class!("AVCaptureDevice"),"requestAccessForMediaType:completionHandler:",AVMediaTypeVideo=>Id,&PERMISSION=>*const Block;());
            while authorization() == 0 {
                if stop.load(Ordering::Acquire) {
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
        if authorization() != 3 {
            return Err("Allow Camera in macOS Privacy & Security".into());
        }
        let mut err = NIL;
        let input = msg!(class!("AVCaptureDeviceInput"),"deviceInputWithDevice:error:",camera=>Id,&mut err=>*mut Id);
        if input.is_null() {
            return Err(text(msg!(err, "localizedDescription")));
        }
        let session = Owned(msg!(class!("AVCaptureSession"), "new"));
        if msg!(session.0,"canAddInput:",input=>Id;i8) == 0 {
            return Err("Cannot attach UVC device".into());
        }
        msg!(session.0,"addInput:",input=>Id;());
        if msg!(session.0,"canSetSessionPreset:",AVCaptureSessionPreset1280x720=>Id;i8) != 0 {
            msg!(session.0,"setSessionPreset:",AVCaptureSessionPreset1280x720=>Id;());
        }
        let output = Owned(msg!(class!("AVCaptureVideoDataOutput"), "new"));
        if msg!(session.0,"canAddOutput:",output.0=>Id;i8) == 0 {
            return Err("Cannot attach UVC output".into());
        }
        msg!(session.0,"addOutput:",output.0=>Id;());
        let formats = msg!(output.0, "availableVideoCVPixelFormatTypes");
        if msg!(formats,"containsObject:",number(BGRA)=>Id;i8) == 0 {
            return Err("USB camera does not support BGRA".into());
        }
        msg!(output.0,"setVideoSettings:",dict(&[(kCVPixelBufferPixelFormatTypeKey,number(BGRA))])=>Id;());
        msg!(output.0,"setAlwaysDiscardsLateVideoFrames:",1=>i8;());
        let delegate = Owned(msg!(delegate_class(), "new"));
        if delegate.0.is_null() {
            return Err("UVC delegate unavailable".into());
        }
        let queue = dispatch_queue_create(c"studio.uvc".as_ptr(), NIL);
        if queue.is_null() {
            return Err("UVC queue unavailable".into());
        }
        let channel = Arc::new(Mutex::new(Delivery {
            callback: Box::new(frame),
            layout: None,
            reuse: None,
            error: None,
            last: Instant::now(),
        }));
        channels()
            .lock()
            .unwrap()
            .insert(delegate.0 as usize, channel.clone());
        msg!(output.0,"setSampleBufferDelegate:queue:",delegate.0=>Id,queue=>Id;());
        msg!(session.0,"startRunning";());
        let result = loop {
            let _pool = Pool::new();
            if stop.load(Ordering::Acquire) {
                break Ok(());
            }
            if msg!(session.0,"isRunning";i8) == 0 || msg!(camera,"isConnected";i8) == 0 {
                break Err("UVC capture stopped".into());
            }
            {
                let Ok(mut delivery) = channel.lock() else {
                    break Err("UVC receiver failed".into());
                };
                if let Some(err) = delivery.error.take() {
                    break Err(err);
                }
                if delivery.last.elapsed() > Duration::from_secs(10) {
                    break Err("No video from USB camera".into());
                }
            }
            thread::sleep(Duration::from_millis(60));
        };
        channels().lock().unwrap().remove(&(delegate.0 as usize));
        msg!(output.0,"setSampleBufferDelegate:queue:",NIL=>Id,NIL=>Id;());
        msg!(session.0,"stopRunning";());
        dispatch_sync_f(queue, NIL, done);
        dispatch_release(queue);
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uvc_delegate() {
        let _pool = Pool::new();
        let obj = Owned(unsafe { msg!(delegate_class(), "new") });
        assert!(!obj.0.is_null());
        let selector = unsafe {
            sel_registerName(c"captureOutput:didOutputSampleBuffer:fromConnection:".as_ptr())
        };
        assert_ne!(
            unsafe { msg!(obj.0,"respondsToSelector:",selector=>Id;i8) },
            0
        );
    }

    #[test]
    fn sample_delivery_preserves_pal_aspect() {
        unsafe extern "C" {
            fn CVPixelBufferCreate(
                allocator: Id,
                width: usize,
                height: usize,
                format: u32,
                attributes: Id,
                buf: *mut Id,
            ) -> i32;
            fn CMVideoFormatDescriptionCreateForImageBuffer(
                allocator: Id,
                image: Id,
                description: *mut Id,
            ) -> i32;
            fn CMSampleBufferCreateReadyWithImageBuffer(
                allocator: Id,
                image: Id,
                description: Id,
                timing: *const Time,
                sample: *mut Id,
            ) -> i32;
        }
        let _pool = Pool::new();
        unsafe {
            let device = Owned(msg!(class!("AVCaptureVideoDataOutput"), "new"));
            let fmt = sel_registerName(c"availableVideoCVPixelFormatTypes".as_ptr());
            assert_ne!(msg!(device.0,"respondsToSelector:",fmt=>Id;i8), 0);
            let mut raw = NIL;
            assert_eq!(CVPixelBufferCreate(NIL, 720, 576, BGRA, NIL, &mut raw), 0);
            let pixel = Pixel(raw);
            {
                let _lock = Lock::new(pixel.0, 0).unwrap();
                std::ptr::write_bytes(
                    CVPixelBufferGetBaseAddress(raw),
                    125,
                    CVPixelBufferGetDataSize(raw),
                );
            }
            let mut fmt = NIL;
            assert_eq!(
                CMVideoFormatDescriptionCreateForImageBuffer(NIL, pixel.0, &mut fmt),
                0
            );
            let description = Pixel(fmt);
            let mut sample = NIL;
            let timing = [time(40), time(0), time(0)];
            assert_eq!(
                CMSampleBufferCreateReadyWithImageBuffer(
                    NIL,
                    pixel.0,
                    description.0,
                    timing.as_ptr(),
                    &mut sample
                ),
                0
            );
            let ready = Pixel(sample);
            let mut delivery = Delivery {
                callback: Box::new(Some),
                layout: None,
                reuse: None,
                error: None,
                last: Instant::now(),
            };
            delivery.deliver(ready.0).unwrap();
            let frame = delivery.reuse.unwrap();
            assert_eq!(frame.len(), BYTES);
            assert_eq!(
                &frame[239 * 4..241 * 4],
                &[0, 0, 0, 255, 125, 125, 125, 255]
            );
        }
    }
}
