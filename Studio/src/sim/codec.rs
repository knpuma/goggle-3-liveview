// Apple Silicon path. ScreenCaptureKit and VideoToolbox share CVPixelBuffers.
// Only the small, throttled monitor image is converted to RGB on the CPU.
#![allow(non_upper_case_globals)]
use super::Fault;
use eframe::egui;
use std::{
    ffi::c_void,
    ptr::null_mut as nil,
    sync::mpsc::{Receiver, Sender, channel},
};
pub type Obj = *mut c_void;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Time {
    pub value: i64,
    pub scale: i32,
    pub flags: u32,
    pub epoch: i64,
}
impl Time {
    pub fn new(value: i64, scale: i32) -> Self {
        Self {
            value,
            scale,
            flags: 1,
            epoch: 0,
        }
    }
}
unsafe impl objc2::encode::Encode for Time {
    const ENCODING: objc2::encode::Encoding = objc2::encode::Encoding::Struct(
        "?",
        &[
            objc2::encode::Encoding::LongLong,
            objc2::encode::Encoding::Int,
            objc2::encode::Encoding::UInt,
            objc2::encode::Encoding::LongLong,
        ],
    );
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFRelease(p: *const std::ffi::c_void);
    pub fn CFRetain(p: Obj) -> Obj;
    fn CFDictionaryCreate(
        alloc: Obj,
        keys: *const Obj,
        values: *const Obj,
        count: isize,
        k: Obj,
        v: Obj,
    ) -> Obj;
    fn CFNumberCreate(a: Obj, t: isize, data: *const i32) -> Obj;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    static kCFBooleanTrue: Obj;
    static kCFBooleanFalse: Obj;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferGetFormatDescription(sample: Obj) -> Obj;
    fn CMSampleBufferGetDataBuffer(sample: Obj) -> Obj;
    fn CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
        fmt: Obj,
        i: usize,
        p: *mut *const u8,
        s: *mut usize,
        n: *mut usize,
        h: *mut i32,
    ) -> i32;
    fn CMBlockBufferGetDataLength(block: Obj) -> usize;
    fn CMBlockBufferGetDataPointer(
        block: Obj,
        offset: usize,
        length: *mut usize,
        total: *mut usize,
        out: *mut *mut u8,
    ) -> i32;
    fn CMBlockBufferCopyDataBytes(block: Obj, offset: usize, length: usize, out: *mut u8) -> i32;
    pub fn CMSampleBufferGetImageBuffer(sample: Obj) -> Obj;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    fn CVPixelBufferCreate(a: Obj, w: usize, h: usize, fmt: u32, attrs: Obj, out: *mut Obj) -> i32;
    fn CVPixelBufferLockBaseAddress(p: Obj, flags: usize) -> i32;
    fn CVPixelBufferUnlockBaseAddress(p: Obj, flags: usize) -> i32;
    fn CVPixelBufferGetBytesPerRowOfPlane(p: Obj, i: usize) -> usize;
    fn CVPixelBufferGetBaseAddressOfPlane(p: Obj, i: usize) -> *mut u8;
    fn CVPixelBufferGetWidth(p: Obj) -> usize;
    fn CVPixelBufferGetHeight(p: Obj) -> usize;
    fn CVPixelBufferGetPlaneCount(p: Obj) -> usize;
    static kCVPixelBufferIOSurfacePropertiesKey: Obj;
}
#[repr(C)]
struct DecodeCallback {
    func: extern "C" fn(Obj, Obj, i32, u32, Obj, Time, Time),
    data: Obj,
}
#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTCompressionSessionCreate(
        a: Obj,
        w: i32,
        h: i32,
        t: u32,
        spec: Obj,
        attrs: Obj,
        alloc: Obj,
        callback: extern "C" fn(Obj, Obj, i32, u32, Obj),
        context: Obj,
        out: *mut Obj,
    ) -> i32;
    fn VTCompressionSessionPrepareToEncodeFrames(session: Obj) -> i32;
    fn VTCompressionSessionEncodeFrame(
        session: Obj,
        image: Obj,
        pts: Time,
        duration: Time,
        props: Obj,
        token: Obj,
        flags: *mut u32,
    ) -> i32;
    fn VTCompressionSessionInvalidate(session: Obj);
    fn VTSessionSetProperty(session: Obj, k: Obj, v: Obj) -> i32;
    fn VTDecompressionSessionCreate(
        a: Obj,
        format: Obj,
        spec: Obj,
        attrs: Obj,
        callback: *const DecodeCallback,
        out: *mut Obj,
    ) -> i32;
    fn VTDecompressionSessionDecodeFrame(
        session: Obj,
        sample: Obj,
        flags: u32,
        token: Obj,
        info: *mut u32,
    ) -> i32;
    fn VTDecompressionSessionWaitForAsynchronousFrames(session: Obj) -> i32;
    fn VTDecompressionSessionInvalidate(session: Obj);
    static kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder: Obj;
    static kVTCompressionPropertyKey_ProfileLevel: Obj;
    static kVTProfileLevel_H264_High_AutoLevel: Obj;
    static kVTCompressionPropertyKey_RealTime: Obj;
    static kVTCompressionPropertyKey_ExpectedFrameRate: Obj;
    static kVTCompressionPropertyKey_AverageBitRate: Obj;
    static kVTCompressionPropertyKey_MaxKeyFrameInterval: Obj;
    static kVTCompressionPropertyKey_AllowFrameReordering: Obj;
}
pub struct Surface(pub Obj);
// CVPixelBuffer and CMSampleBuffer are retained across framework callbacks.
// Buffers are read only once submitted and released on the consuming thread.
unsafe impl Send for Surface {}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.0.is_null() {
                CFRelease(self.0)
            }
        }
    }
}
pub const NV12: u32 = u32::from_be_bytes(*b"420v");
impl Surface {
    pub fn pattern(tick: u32) -> Result<Self, Fault> {
        unsafe {
            let mut p = nil();
            let dict = Surface(CFDictionaryCreate(
                nil(),
                nil(),
                nil(),
                0,
                std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks) as Obj,
                std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks) as Obj,
            ));
            let attrs = Surface(CFDictionaryCreate(
                nil(),
                &kCVPixelBufferIOSurfacePropertiesKey,
                &dict.0,
                1,
                std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks) as Obj,
                std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks) as Obj,
            ));
            if CVPixelBufferCreate(nil(), 1920, 1080, NV12, attrs.0, &mut p) != 0 {
                return Err(Fault::Encoder);
            }
            let frame = Self(p);
            if CVPixelBufferLockBaseAddress(p, 0) != 0 {
                return Err(Fault::Encoder);
            }
            let mut ramp = [0; 2560];
            for (x, value) in ramp.iter_mut().enumerate() {
                *value = 35 + ((x / 9 + tick as usize) % 180) as u8;
            }
            for plane in 0..2 {
                let base = CVPixelBufferGetBaseAddressOfPlane(p, plane);
                let stride = CVPixelBufferGetBytesPerRowOfPlane(p, plane);
                if plane == 0 {
                    for row in 0..1080 {
                        std::ptr::copy_nonoverlapping(
                            ramp.as_ptr().add(row / 2),
                            base.add(stride * row),
                            1920,
                        );
                    }
                } else {
                    for x in (0..1920).step_by(2) {
                        *base.add(x) = 74 + 15 * (x / 240) as u8;
                        *base.add(x + 1) = 180 - 12 * (x / 240) as u8;
                    }
                    for row in 1..540 {
                        std::ptr::copy_nonoverlapping(base, base.add(stride * row), 1920);
                    }
                }
            }
            CVPixelBufferUnlockBaseAddress(p, 0);
            Ok(frame)
        }
    }
    pub fn preview(&self) -> Option<egui::ColorImage> {
        unsafe {
            let p = self.0;
            if CVPixelBufferGetWidth(p) != 1920
                || CVPixelBufferGetHeight(p) != 1080
                || CVPixelBufferGetPlaneCount(p) != 2
                || CVPixelBufferLockBaseAddress(p, 1) != 0
            {
                return None;
            }
            let y = CVPixelBufferGetBaseAddressOfPlane(p, 0);
            let uv = CVPixelBufferGetBaseAddressOfPlane(p, 1);
            let ys = CVPixelBufferGetBytesPerRowOfPlane(p, 0);
            let cs = CVPixelBufferGetBytesPerRowOfPlane(p, 1);
            let mut rgb = Vec::with_capacity(480 * 270);
            if !y.is_null() && !uv.is_null() && ys >= 1920 && cs >= 1920 {
                let byte = |x: i32| ((x + 128) >> 8).clamp(0, 255) as u8;
                for row in 0..270 {
                    for x in (0..1920).step_by(4) {
                        let l = 298 * (*y.add(row * 4 * ys + x) as i32 - 16);
                        let c = uv.add(row * 2 * cs + x);
                        let u = *c as i32 - 128;
                        let v = *c.add(1) as i32 - 128;
                        rgb.push(egui::Color32::from_rgb(
                            byte(l + 409 * v),
                            byte(l - 100 * u - 208 * v),
                            byte(l + 516 * u),
                        ));
                    }
                }
            }
            CVPixelBufferUnlockBaseAddress(p, 1);
            (!rgb.is_empty()).then_some(egui::ColorImage {
                size: [480, 270],
                pixels: rgb,
            })
        }
    }
}
extern "C" fn encoded(ctx: Obj, _: Obj, status: i32, _: u32, sample: Obj) {
    unsafe {
        let tx = &*ctx.cast::<Sender<Option<Surface>>>();
        let _ = tx.send((status == 0 && !sample.is_null()).then(|| Surface(CFRetain(sample))));
    }
}
pub struct Encoder {
    session: Obj,
    _tx: Box<Sender<Option<Surface>>>,
    rx: Receiver<Option<Surface>>,
    pending: u8,
}
impl Encoder {
    pub fn new(fps: i32, bitrate: i32) -> Result<Self, Fault> {
        let (tx, rx) = channel();
        let mut tx = Box::new(tx);
        unsafe {
            let spec = Surface(CFDictionaryCreate(
                nil(),
                &kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder,
                &kCFBooleanTrue,
                1,
                std::ptr::addr_of!(kCFTypeDictionaryKeyCallBacks) as Obj,
                std::ptr::addr_of!(kCFTypeDictionaryValueCallBacks) as Obj,
            ));
            let mut session = nil();
            if VTCompressionSessionCreate(
                nil(),
                1920,
                1080,
                u32::from_be_bytes(*b"avc1"),
                spec.0,
                nil(),
                nil(),
                encoded,
                (&mut *tx as *mut Sender<Option<Surface>>).cast(),
                &mut session,
            ) != 0
            {
                return Err(Fault::Encoder);
            }
            let encoder = Self {
                session,
                _tx: tx,
                rx,
                pending: 0,
            };
            for (k, v) in [
                (
                    kVTCompressionPropertyKey_ProfileLevel,
                    kVTProfileLevel_H264_High_AutoLevel,
                ),
                (kVTCompressionPropertyKey_RealTime, kCFBooleanTrue),
                (
                    kVTCompressionPropertyKey_AllowFrameReordering,
                    kCFBooleanFalse,
                ),
            ] {
                if VTSessionSetProperty(session, k, v) != 0 {
                    return Err(Fault::Encoder);
                }
            }
            for (k, n) in [
                (kVTCompressionPropertyKey_ExpectedFrameRate, fps),
                (kVTCompressionPropertyKey_MaxKeyFrameInterval, fps),
                (kVTCompressionPropertyKey_AverageBitRate, bitrate),
            ] {
                let number = Surface(CFNumberCreate(nil(), 3, &n));
                if VTSessionSetProperty(session, k, number.0) != 0 {
                    return Err(Fault::Encoder);
                }
            }
            if VTCompressionSessionPrepareToEncodeFrames(session) != 0 {
                return Err(Fault::Encoder);
            }
            Ok(encoder)
        }
    }
    pub fn submit(&mut self, frame: &Surface, us: i64) -> Result<bool, Fault> {
        if self.pending >= 3 {
            return Ok(false);
        }
        if unsafe {
            VTCompressionSessionEncodeFrame(
                self.session,
                frame.0,
                Time::new(us, 1_000_000),
                Time::default(),
                nil(),
                nil(),
                nil(),
            )
        } != 0
        {
            return Err(Fault::Encoder);
        }
        self.pending += 1;
        Ok(true)
    }
    pub fn next(&mut self) -> Result<Option<Surface>, Fault> {
        match self.rx.try_recv() {
            Ok(p) => {
                self.pending = self.pending.saturating_sub(1);
                p.map(Some).ok_or(Fault::Encoder)
            }
            Err(_) => Ok(None),
        }
    }
}
impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            VTCompressionSessionInvalidate(self.session);
            CFRelease(self.session)
        }
    }
}
pub fn unit(sample: &Surface, raw: &mut Vec<u8>, out: &mut Vec<u8>) -> Result<bool, Fault> {
    unsafe {
        let fmt = CMSampleBufferGetFormatDescription(sample.0);
        let b = CMSampleBufferGetDataBuffer(sample.0);
        if fmt.is_null() || b.is_null() {
            return Err(Fault::Encoder);
        }
        let (mut count, mut prefix) = (0, 0);
        if CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
            fmt,
            0,
            nil(),
            nil(),
            &mut count,
            &mut prefix,
        ) != 0
            || !(1..=4).contains(&prefix)
        {
            return Err(Fault::Encoder);
        }
        let n = CMBlockBufferGetDataLength(b);
        if !(1..=8 << 20).contains(&n) {
            return Err(Fault::Encoder);
        }
        // Avoid copying contiguous encoded frames out of VideoToolbox twice.
        let mut contiguous = 0;
        let mut data = nil();
        let raw = if CMBlockBufferGetDataPointer(b, 0, &mut contiguous, nil(), &mut data) == 0
            && contiguous == n
            && !data.is_null()
        {
            std::slice::from_raw_parts(data, n)
        } else {
            raw.resize(n, 0);
            if CMBlockBufferCopyDataBytes(b, 0, n, raw.as_mut_ptr()) != 0 {
                return Err(Fault::Encoder);
            }
            raw.as_slice()
        };
        out.clear();
        out.extend_from_slice(&[0, 0, 1, 9, 240]);
        let mut key = false;
        let mut rest = raw;
        while !rest.is_empty() {
            let Some((head, body)) = rest.split_at_checked(prefix as usize) else {
                return Err(Fault::Encoder);
            };
            let len = head.iter().fold(0usize, |x, &v| (x << 8) | v as usize);
            if len == 0 || len > body.len() {
                return Err(Fault::Encoder);
            }
            if body[0] & 31 == 5 && !key {
                key = true;
                for i in 0..count {
                    let mut p = nil::<u8>() as *const u8;
                    let mut len = 0;
                    if CMVideoFormatDescriptionGetH264ParameterSetAtIndex(
                        fmt,
                        i,
                        &mut p,
                        &mut len,
                        nil(),
                        nil(),
                    ) != 0
                        || p.is_null()
                    {
                        return Err(Fault::Encoder);
                    }
                    out.extend_from_slice(&[0, 0, 0, 1]);
                    out.extend_from_slice(std::slice::from_raw_parts(p, len));
                }
            }
            rest = &body[len..];
        }
        rest = raw;
        while !rest.is_empty() {
            let (head, body) = rest.split_at(prefix as usize);
            let len = head.iter().fold(0usize, |x, &v| (x << 8) | v as usize);
            out.extend_from_slice(&[0, 0, 1]);
            out.extend_from_slice(&body[..len]);
            rest = &body[len..];
        }
        Ok(key)
    }
}
pub struct Decoder(Obj, Box<std::sync::atomic::AtomicBool>);
extern "C" fn decoded(data: Obj, _: Obj, status: i32, _: u32, image: Obj, _: Time, _: Time) {
    unsafe {
        (&*data.cast::<std::sync::atomic::AtomicBool>()).store(
            status == 0 && !image.is_null(),
            std::sync::atomic::Ordering::Release,
        )
    }
}
impl Decoder {
    pub fn new() -> Self {
        Self(nil(), Box::default())
    }
    pub fn decode(&mut self, sample: &Surface) -> Result<(), Fault> {
        unsafe {
            if self.0.is_null() {
                let cb = DecodeCallback {
                    func: decoded,
                    data: (&mut *self.1 as *mut std::sync::atomic::AtomicBool).cast(),
                };
                if VTDecompressionSessionCreate(
                    nil(),
                    CMSampleBufferGetFormatDescription(sample.0),
                    nil(),
                    nil(),
                    &cb,
                    &mut self.0,
                ) != 0
                {
                    return Err(Fault::Encoder);
                }
            }
            self.1.store(false, std::sync::atomic::Ordering::Release);
            if VTDecompressionSessionDecodeFrame(self.0, sample.0, 0, nil(), nil()) != 0
                || VTDecompressionSessionWaitForAsynchronousFrames(self.0) != 0
                || !self.1.load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(Fault::Encoder);
            }
            Ok(())
        }
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                VTDecompressionSessionInvalidate(self.0);
                CFRelease(self.0)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardware_roundtrip() {
        let mut e = Encoder::new(60, 40_000_000).unwrap();
        let mut d = Decoder::new();
        let mut raw = vec![];
        let mut data = vec![];
        let mut accepted = 0;
        let mut decoded = 0;
        let first = std::time::Instant::now();
        let mut file = std::env::var("FPV_SIM_TEST_DUMP")
            .ok()
            .map(|p| std::fs::File::create(p).unwrap());
        while first.elapsed().as_secs() < 5 && decoded < 12 {
            if accepted < 16 {
                let f = Surface::pattern(accepted).unwrap();
                if accepted == 0 {
                    assert_eq!(f.preview().unwrap().pixels.len(), 480 * 270);
                }
                if e.submit(&f, accepted as i64 * 16667).unwrap() {
                    accepted += 1;
                }
            }
            while let Some(sample) = e.next().unwrap() {
                let key = unit(&sample, &mut raw, &mut data).unwrap();
                if decoded == 0 {
                    assert!(key);
                    assert!(data.starts_with(&[0, 0, 1, 9, 240, 0, 0, 0, 1]));
                }
                if let Some(f) = &mut file {
                    use std::io::Write;
                    f.write_all(&data).unwrap();
                }
                d.decode(&sample).unwrap();
                decoded += 1;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(decoded >= 12);
    }
}
