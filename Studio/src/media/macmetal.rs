//! Render a mosaic directly into the two planes of a VideoToolbox buffer.
//! No RGB intermediate, readback or additional GPU copy on unified memory.
use super::*;

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> Id;
}
#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVMetalTextureUsage: Id;
    fn CVMetalTextureCacheCreate(
        allocator: Id,
        attrs: Id,
        device: Id,
        texture_attrs: Id,
        out: *mut Id,
    ) -> i32;
    fn CVMetalTextureCacheCreateTextureFromImage(
        allocator: Id,
        cache: Id,
        pixel: Id,
        attrs: Id,
        format: usize,
        width: usize,
        height: usize,
        plane: usize,
        out: *mut Id,
    ) -> i32;
    fn CVMetalTextureGetTexture(texture: Id) -> Id;
}
unsafe extern "C" {
    fn getpagesize() -> i32;
    fn malloc_size(ptr: *const c_void) -> usize;
}

#[repr(C)]
struct Extent(usize, usize, usize);

#[derive(Default)]
pub(super) enum GridRenderer {
    #[default]
    Idle,
    Starting(thread::JoinHandle<Option<Pipeline>>),
    Ready(Pipeline),
    Cpu,
}
impl GridRenderer {
    pub(super) fn draw(&mut self, frames: &Grid, pixel: Id) -> bool {
        // Pure NV12 downsampling is a single SIMD pass. On unified memory
        // submitting a GPU command is more expensive than that pass alone.
        // BGRA feeds also need scaling and BT.709 conversion, which benefit
        // from the compute kernel even when mixed with NV12 sources.
        if !frames.iter().flatten().any(|f| f.pixels.len() == BYTES) {
            return false;
        }
        match self {
            Self::Idle => {
                // Compile off the recording thread. The existing scaler fills
                // the encoder's buffer until the GPU pipeline is ready.
                *self = thread::Builder::new()
                    .name("FPV Metal".into())
                    .spawn(Pipeline::new)
                    .map(Self::Starting)
                    .unwrap_or(Self::Cpu);
                return false;
            }
            Self::Starting(job) if job.is_finished() => {
                let Self::Starting(job) = std::mem::replace(self, Self::Cpu) else {
                    unreachable!()
                };
                if let Ok(Some(pipe)) = job.join() {
                    *self = Self::Ready(pipe);
                }
            }
            _ => {}
        }
        if let Self::Ready(pipe) = self {
            if pipe.render(frames, pixel).is_some() {
                return true;
            }
            // Never drop a frame on allocation, mapping or command failure.
            *self = Self::Cpu;
        }
        false
    }
}

pub(super) struct Pipeline {
    queue: Owned,
    state: Owned,
    cache: Pixel,
    device: Owned,
    page: usize,
}
// Only Metal objects and a Core Video texture cache cross the setup thread.
// They transfer exclusively before the first command encoder is created.
unsafe impl Send for Pipeline {}

fn owned(obj: Id) -> Option<Owned> {
    (!obj.is_null()).then(|| Owned(obj))
}
impl Pipeline {
    fn new() -> Option<Self> {
        let _pool = Pool::new();
        unsafe {
            let device = owned(MTLCreateSystemDefaultDevice())?;
            if msg!(device.0, "hasUnifiedMemory";i8) == 0 {
                return None;
            }
            let source = concat!(include_str!("grid.metal"), "\0");
            let ns = |s: *const c_char| msg!(class!("NSString"), "stringWithUTF8String:", s=>*const c_char);
            let library = owned(msg!(device.0, "newLibraryWithSource:options:error:",
                ns(source.as_ptr().cast())=>Id, NIL=>Id, NIL=>Id))?;
            let function =
                owned(msg!(library.0, "newFunctionWithName:", ns(c"grid".as_ptr())=>Id))?;
            let state = owned(
                msg!(device.0, "newComputePipelineStateWithFunction:error:", function.0=>Id, NIL=>Id),
            )?;
            if msg!(state.0,"maxTotalThreadsPerThreadgroup";usize) < 256 {
                return None;
            }
            let queue = owned(msg!(device.0, "newCommandQueue"))?;
            let mut cache = NIL;
            let write = dict(&[(kCVMetalTextureUsage, number(2))]); // MTLTextureUsageShaderWrite
            if CVMetalTextureCacheCreate(NIL, NIL, device.0, write, &mut cache) != 0
                || cache.is_null()
            {
                return None;
            }
            Some(Self {
                queue,
                state,
                cache: Pixel(cache),
                device,
                page: getpagesize() as usize,
            })
        }
    }

    fn texture(&self, pixel: Id, plane: usize, format: usize) -> Option<Pixel> {
        unsafe {
            let mut texture = NIL;
            if CVMetalTextureCacheCreateTextureFromImage(
                NIL,
                self.cache.0,
                pixel,
                NIL,
                format,
                W >> plane,
                H >> plane,
                plane,
                &mut texture,
            ) != 0
                || texture.is_null()
            {
                return None;
            }
            Some(Pixel(texture))
        }
    }

    fn render(&self, frames: &Grid, pixel: Id) -> Option<()> {
        // Keep the frame Arcs, Metal objects and CVMetalTexture references
        // live until GPU completion. Inputs are read-only and never escape.
        let _pool = Pool::new();
        unsafe {
            let y = self.texture(pixel, 0, 10)?; // MTLPixelFormatR8Unorm
            let uv = self.texture(pixel, 1, 30)?; // MTLPixelFormatRG8Unorm
            let luma = CVMetalTextureGetTexture(y.0);
            let chroma = CVMetalTextureGetTexture(uv.0);
            if luma.is_null() || chroma.is_null() {
                return None;
            }
            let mut formats = [0u32; 4];
            let mut buffers: [Option<Owned>; 4] = Default::default();
            for (slot, frame) in frames.iter().enumerate() {
                let Some(f) = frame else { continue };
                formats[slot] = match f.pixels.len() {
                    nv12::SIZE => 1,
                    BYTES => 2,
                    _ => return None,
                };
                // Darwin's system allocator normally provides entire pages
                // for both frame sizes. Do not map pages outside this Vec's
                // allocation. The shader never reads the trailing padding.
                let ptr = f.pixels.as_ptr().cast::<c_void>();
                let size = f.pixels.len().next_multiple_of(self.page);
                if ptr as usize % self.page != 0 || malloc_size(ptr) < size {
                    return None;
                }
                buffers[slot] = Some(owned(
                    msg!(self.device.0, "newBufferWithBytesNoCopy:length:options:deallocator:",
                    ptr=>*const c_void, size=>usize, 0=>usize, NIL=>Id),
                )?);
            }
            let first = buffers.iter().flatten().next()?;
            let command = msg!(self.queue.0, "commandBuffer");
            let compute = msg!(command, "computeCommandEncoder");
            if compute.is_null() {
                return None;
            }
            msg!(compute,"setComputePipelineState:",self.state.0=>Id;());
            for (slot, buffer) in buffers.iter().enumerate() {
                // Absent feeds emit black. Bind a valid dummy resource to
                // satisfy Metal validation even in the untaken shader branch.
                msg!(compute,"setBuffer:offset:atIndex:",buffer.as_ref().unwrap_or(first).0=>Id,
                    0=>usize, slot=>usize;());
            }
            msg!(compute,"setBytes:length:atIndex:",formats.as_ptr()=>*const u32,16=>usize,4=>usize;());
            msg!(compute,"setTexture:atIndex:",luma=>Id,0=>usize;());
            msg!(compute,"setTexture:atIndex:",chroma=>Id,1=>usize;());
            msg!(compute,"dispatchThreadgroups:threadsPerThreadgroup:",
                Extent((W / 2).div_ceil(16),(H / 2).div_ceil(16),1)=>Extent,Extent(16,16,1)=>Extent;());
            msg!(compute,"endEncoding";());
            msg!(command,"commit";());
            msg!(command,"waitUntilCompleted";());
            (msg!(command,"status";usize) == 4).then_some(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" {
        fn CVPixelBufferCreate(
            allocator: Id,
            width: usize,
            height: usize,
            format: u32,
            attrs: Id,
            pixel: *mut Id,
        ) -> i32;
        fn clock_gettime_nsec_np(clock: u32) -> u64;
    }

    fn image(slot: usize, bgra: bool) -> Arc<crate::engine::Frame> {
        let mut pixels = vec![0; if bgra { BYTES } else { nv12::SIZE }];
        for (i, p) in pixels.iter_mut().enumerate() {
            *p = ((i ^ (i >> 7) ^ (i >> 13)).wrapping_mul(37 + 2 * slot)) as u8;
        }
        Arc::new(crate::engine::Frame {
            pixels,
            number: 1,
            at: Instant::now(),
            spare: Default::default(),
        })
    }

    #[test]
    #[ignore = "requires a unified-memory Metal device"]
    fn metal_matches_cpu() {
        let _pool = Pool::new();
        let pipe = Pipeline::new().expect("Metal compute pipeline");
        let pixel = unsafe {
            let attrs = dict(&[
                (kCVPixelBufferIOSurfacePropertiesKey, dict(&[])),
                (
                    kCVPixelBufferMetalCompatibilityKey,
                    msg!(class!("NSNumber"),"numberWithBool:",1=>i8),
                ),
            ]);
            let mut pixel = NIL;
            assert_eq!(CVPixelBufferCreate(NIL, W, H, NV12, attrs, &mut pixel), 0);
            Pixel(pixel)
        };
        let mut expected = vec![0; nv12::SIZE];
        let (y, uv) = expected.split_at_mut(W * H);
        for n in [0, 1, 2, 4] {
            let frames: Grid = std::array::from_fn(|i| (n != 2 || i != 3).then(|| image(i, i < n)));
            let run = |f: &mut dyn FnMut()| {
                let t = unsafe { clock_gettime_nsec_np(12) };
                let start = Instant::now();
                for _ in 0..32 {
                    f();
                }
                let cpu = unsafe { clock_gettime_nsec_np(12) - t };
                (cpu / 32_000, start.elapsed().as_micros() / 32)
            };
            let cpu = run(&mut || nv12::write(Video::Grid(&frames), y, W, uv, W));
            let gpu = run(&mut || pipe.render(&frames, pixel.0).expect("Metal command"));
            println!("{n} BGRA buffers, CPU and wall µs per image. Native {cpu:?}, Metal {gpu:?}");
            unsafe {
                assert_eq!(CVPixelBufferLockBaseAddress(pixel.0, 1), 0);
                let _lock = Lock(pixel.0, 1);
                for (i, src) in [&*y, &*uv].into_iter().enumerate() {
                    let ptr = CVPixelBufferGetBaseAddressOfPlane(pixel.0, i);
                    let pitch = CVPixelBufferGetBytesPerRowOfPlane(pixel.0, i);
                    assert!(pitch >= W && !ptr.is_null());
                    for (line, row) in src.chunks_exact(W).enumerate() {
                        let actual = std::slice::from_raw_parts(ptr.add(line * pitch), W);
                        assert!(row == actual, "plane {i} row {line}");
                    }
                }
            }
        }
    }
}
