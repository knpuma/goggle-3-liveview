//! Media Foundation / Direct3D 11 interop. Each writer owns its allocator,
//! processor and views. A sample returns to the pool only after the hardware
//! transform releases its final COM reference.
use super::*;
use std::sync::{Mutex, Weak};

const FACTORY: Guid = guid(0x770aae78_f26f_4dba_a829_253c83d1b387);
const MULTITHREAD: Guid = guid(0x9b7e4e00_342c_4106_a19f_4f2704f689f0);
const DEVICE: Guid = guid(0x10ec4d5b_975a_4689_b9e4_d0aac30fe333);
const CONTEXT: Guid = guid(0x61f21c45_3c0e_4a74_9cea_67100d9ad5e4);
const TEXTURE: Guid = guid(0x6f15aaf2_d208_4e89_9ab4_489535d34f9c);
const DXGI_BUFFER: Guid = guid(0xe7174cfa_1c9e_48b1_8866_626226bfc258);
const ALLOCATOR: Guid = guid(0x545b3a48_3283_4f62_866f_a62d8f598f9f);
const BIND_FLAGS: Guid = guid(0xeacf97ad_065c_4408_bee3_fdcbfd128be2);
const D3D_MANAGER: Guid = guid(0xec822da2_e1e9_4b29_a0d8_563c719f5269);
const ONLY_HW: Guid = guid(0xf9074427_bf8b_4f69_bbaf_524969056fb6);
const ADAPTER_LUID: Guid = guid(0x1d39518c_e220_4da8_a07f_ba172552d6b1);
const ENCODER: Guid = guid(0xf79eac7d_e545_4387_bdee_d647d7bde42a);
const SINK_WRITER_EX: Guid = guid(0x588d72ab_5bc1_496a_8714_b70617141b25);
const D3D11_AWARE: Guid = guid(0x206b4fc8_fcf9_4c51_afe3_9764369e33a0);
const HW_URL: Guid = guid(0x2fb866ac_b078_4942_ab6c_003d05cda674);
const MFT_NAME: Guid = guid(0x314ffbae_5b41_4c95_9c19_4e7d586face3);
const MFT_CLSID: Guid = guid(0x6821c42b_65a4_4e82_99bc_9a88205ecd0c);
const NV12: u32 = 103;
const BGRA: u32 = 87;
const RENDER_TARGET: u32 = 0x20;
const ENCODE: u32 = 0x400;

#[link(name = "dxgi")]
unsafe extern "system" {
    fn CreateDXGIFactory1(iid: *const Guid, out: *mut Ptr) -> i32;
}
#[link(name = "d3d11")]
unsafe extern "system" {
    fn D3D11CreateDevice(
        adapter: Ptr,
        kind: u32,
        software: Ptr,
        flags: u32,
        levels: *const u32,
        count: u32,
        sdk: u32,
        device: *mut Ptr,
        level: *mut u32,
        context: *mut Ptr,
    ) -> i32;
}
#[link(name = "mfplat")]
unsafe extern "system" {
    fn MFCreateDXGIDeviceManager(token: *mut u32, manager: *mut Ptr) -> i32;
    fn MFCreateVideoSampleAllocatorEx(iid: *const Guid, out: *mut Ptr) -> i32;
    fn MFTEnum2(
        category: Guid,
        flags: u32,
        input: *const [Guid; 2],
        output: *const [Guid; 2],
        options: Ptr,
        items: *mut *mut Ptr,
        len: *mut u32,
    ) -> i32;
}

// Unlike the HRESULT methods in win.rs, state setters on D3D contexts
// return void. Keep their ABI separate.
macro_rules! set_state {
    ($obj:expr, $slot:literal $(, $arg:expr => $ty:ty)*) => {{
        let ptr: Ptr = $obj;
        let vtable = *(ptr as *const *const Ptr);
        let method: unsafe extern "system" fn(Ptr, $($ty),*) = std::mem::transmute(*vtable.add($slot));
        method(ptr, $($arg),*)
    }};
}

impl Com {
    pub(super) fn query(&self, iid: Guid) -> Res<Self> {
        Self::new(|p| unsafe { call!(self.0,0,&iid=>*const Guid,p=>*mut Ptr) })
    }
}
impl Attr {
    fn clsid(&self) -> Option<Guid> {
        let mut id = Guid::default();
        unsafe {
            check(call!(self.ptr(),10,&MFT_CLSID=>*const Guid,&mut id=>*mut Guid)).ok()?;
        }
        Some(id)
    }
}

#[repr(C)]
struct AdapterDesc {
    description: [u16; 128],
    vendor: u32,
    device: u32,
    subsystem: u32,
    revision: u32,
    memory: [usize; 3],
    luid: [u32; 2],
    flags: u32,
}

pub(super) struct Adapter {
    adapter: Com,
    id: [u32; 2],
    pub(super) vendor: &'static str,
    encoders: Vec<Option<Guid>>,
}

fn vendor(id: u32) -> &'static str {
    match id {
        0x8086 => "Intel",
        0x10de => "NVIDIA",
        0x1002 | 0x1022 => "AMD",
        0x5143 => "Qualcomm",
        _ => "DXGI",
    }
}

// Probe by codec and adapter LUID, so an H.264-only device doesn't block
// a second GPU that can encode HEVC. The DXGI default adapter is tried first.
fn encoders(id: [u32; 2], codec: Guid) -> Res<Vec<Option<Guid>>> {
    unsafe {
        let options = Attr::new()?;
        check(
            call!(options.ptr(),26,&ADAPTER_LUID=>*const Guid,id.as_ptr().cast()=>*const u8,8=>u32),
        )?;
        let mut items = null_mut();
        let mut count = 0;
        check(MFTEnum2(
            ENCODER,
            4,
            &[VIDEO, NV12_FORMAT],
            &[VIDEO, codec],
            options.ptr(),
            &mut items,
            &mut count,
        ))?;
        let mut found = Vec::new();
        if !items.is_null() {
            for &ptr in std::slice::from_raw_parts(items, count as usize) {
                if !ptr.is_null() {
                    let activate = Attr(Com(ptr));
                    found.push(activate.clsid());
                }
            }
            CoTaskMemFree(items.cast());
        }
        Ok(found)
    }
}

pub(crate) fn display_adapter() -> bool {
    let Ok(factory) = Com::new(|out| unsafe { CreateDXGIFactory1(&FACTORY, out) }) else {
        return false;
    };
    // FFmpeg uses adapter zero by default. Don't try video decode on WARP.
    let Ok(adapter) = Com::new(|p| unsafe { call!(factory.0,12,0=>u32,p=>*mut Ptr) }) else {
        return false;
    };
    let mut desc: AdapterDesc = unsafe { std::mem::zeroed() };
    (unsafe { call!(adapter.0,10,&mut desc=>*mut AdapterDesc) }) >= 0
        && desc.flags & 2 == 0
        && desc.vendor != 0x1414
}

pub(super) fn adapters(codec: Guid) -> Vec<Adapter> {
    let Ok(factory) = Com::new(|out| unsafe { CreateDXGIFactory1(&FACTORY, out) }) else {
        return Vec::new();
    };
    let mut result = Vec::new();
    for index in 0..16 {
        let Ok(adapter) = Com::new(|p| unsafe { call!(factory.0,12,index=>u32,p=>*mut Ptr) })
        else {
            break;
        };
        let mut desc: AdapterDesc = unsafe { std::mem::zeroed() };
        if unsafe { call!(adapter.0,10,&mut desc=>*mut AdapterDesc) } < 0 || desc.flags & 2 != 0 {
            continue;
        }
        let Ok(encoders) = encoders(desc.luid, codec) else {
            continue;
        };
        if !encoders.is_empty() {
            result.push(Adapter {
                adapter,
                id: desc.luid,
                vendor: vendor(desc.vendor),
                encoders,
            });
        }
    }
    result
}

pub(super) struct Encoder {
    pub(super) aware: bool,
    pub(super) hardware: bool,
    pub(super) name: String,
}

pub(super) fn identify(sink: &Com, stream: u32, adapter: Option<&Adapter>) -> Option<Encoder> {
    let extended = sink.query(SINK_WRITER_EX).ok()?;
    for index in 0..16 {
        let mut category = Guid::default();
        let transform = Com::new(|p| unsafe {
            call!(extended.0,14,stream=>u32,index=>u32,&mut category=>*mut Guid,p=>*mut Ptr)
        })
        .ok()?;
        if category != ENCODER {
            continue;
        }
        let attrs = Attr(Com::new(|p| unsafe { call!(transform.0,8,p=>*mut Ptr) }).ok()?);
        let mut flag = 0u32;
        let aware = unsafe { call!(attrs.ptr(),7,&D3D11_AWARE=>*const Guid,&mut flag=>*mut u32) }
            >= 0
            && flag != 0;
        let hardware = attrs.text(HW_URL).is_ok_and(|s| !s.is_empty())
            || attrs
                .clsid()
                .is_some_and(|id| adapter.is_some_and(|a| a.encoders.contains(&Some(id))));
        let name = attrs.text(MFT_NAME).unwrap_or_default();
        return Some(Encoder {
            aware,
            hardware,
            name,
        });
    }
    None
}

// An immediate context may be called by multiple MFTs. Enable D3D's own
// multithread protection before sharing anything; the Rust wrapper exposes
// no way to disable it. Only the free-threaded D3D objects are shared.
struct Shared {
    id: [u32; 2],
    device: Com,
    context: Com,
}
unsafe impl Send for Shared {}
unsafe impl Sync for Shared {}
static DEVICES: Mutex<Vec<Weak<Shared>>> = Mutex::new(Vec::new());
impl Shared {
    fn get(adapter: &Adapter) -> Res<Arc<Self>> {
        let mut cache = DEVICES.lock().map_err(|_| "D3D11 lock")?;
        cache.retain(|d| d.strong_count() != 0);
        if let Some(device) = cache
            .iter()
            .filter_map(Weak::upgrade)
            .find(|d| d.id == adapter.id)
        {
            return Ok(device);
        }
        let mut context = NIL;
        let device = Com::new(|p| unsafe {
            // UNKNOWN with explicit adapter, BGRA_SUPPORT | VIDEO_SUPPORT.
            D3D11CreateDevice(
                adapter.adapter.0,
                0,
                NIL,
                0x820,
                std::ptr::null(),
                0,
                7,
                p,
                null_mut(),
                &mut context,
            )
        })?;
        if context.is_null() {
            return Err("Missing D3D11 context".into());
        }
        let context = Com(context);
        let mt = context.query(MULTITHREAD)?;
        unsafe {
            call!(mt.0,5,1=>i32);
        }
        let shared = Arc::new(Self {
            id: adapter.id,
            device,
            context,
        });
        cache.push(Arc::downgrade(&shared));
        Ok(shared)
    }
}

pub(super) struct Pool(Com);
impl Pool {
    fn create(input: &Attr, manager: Option<&Com>, bind: u32) -> Res<Self> {
        let allocator = Com::new(|p| unsafe { MFCreateVideoSampleAllocatorEx(&ALLOCATOR, p) })?;
        let attrs = Attr::new()?;
        if let Some(manager) = manager {
            unsafe {
                check(call!(allocator.0,3,manager.0=>Ptr))?;
            }
            attrs.set(BIND_FLAGS, bind)?;
        }
        unsafe {
            check(call!(allocator.0,7,1=>u32,8=>u32,attrs.ptr()=>Ptr,input.ptr()=>Ptr))?;
        }
        Ok(Self(allocator))
    }
    pub(super) fn system(input: &Attr) -> Option<Self> {
        Self::create(input, None, 0).ok()
    }
    pub(super) fn next(&self) -> Res<Com> {
        Com::new(|p| unsafe { call!(self.0.0,6,p=>*mut Ptr) })
    }
}
pub(super) fn buffer(sample: &Com) -> Res<Com> {
    Com::new(|p| unsafe { call!(sample.0,40,0=>u32,p=>*mut Ptr) })
}

// C layouts from d3d11.h. All descriptor fields below are 32-bit words.
#[repr(C)]
#[derive(Default)]
struct TextureDesc {
    width: u32,
    height: u32,
    mips: u32,
    layers: u32,
    format: u32,
    samples: [u32; 2],
    usage: u32,
    bind: u32,
    cpu: u32,
    misc: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Stream {
    enabled: i32,
    output: u32,
    input: u32,
    past: u32,
    future: u32,
    previous: Ptr,
    surface: Ptr,
    next: Ptr,
    previous_right: Ptr,
    right: Ptr,
    next_right: Ptr,
}
struct Input {
    format: u32,
    texture: Com,
    view: Com,
}
impl Shared {
    // All callers create or validate one 1080p, single-subresource texture
    // of the indicated format. UpdateSubresource copies before returning.
    fn upload(&self, texture: &Com, format: u32, bytes: &[u8]) -> Res<()> {
        let pitch = match (format, bytes.len()) {
            (NV12, nv12::SIZE) => W,
            (BGRA, BYTES) => W * 4,
            _ => return Err("Invalid D3D11 image".into()),
        };
        unsafe {
            set_state!(self.context.0,48,texture.0=>Ptr,0=>u32,NIL=>Ptr,bytes.as_ptr()=>*const u8,pitch as u32=>u32,bytes.len() as u32=>u32);
        }
        Ok(())
    }
}

fn output_texture(sample: &Com) -> Res<Com> {
    let dxgi = buffer(sample)?.query(DXGI_BUFFER)?;
    let mut index = 0;
    let texture = Com::new(|p| unsafe { call!(dxgi.0,3,&TEXTURE=>*const Guid,p=>*mut Ptr) })?;
    let mut desc = TextureDesc::default();
    unsafe {
        check(call!(dxgi.0,4,&mut index=>*mut u32))?;
        set_state!(texture.0,10,&mut desc=>*mut TextureDesc);
    }
    if index != 0
        || desc.width != W as u32
        || desc.height != H as u32
        || desc.mips != 1
        || desc.layers != 1
        || desc.format != NV12
        || desc.samples[0] != 1
        || desc.usage != 0
    {
        return Err("Unexpected DXGI encoder surface".into());
    }
    Ok(texture)
}

struct Processor {
    device: Com,
    context: Com,
    formats: Com,
    processor: Com,
    inputs: [Option<Input>; 4],
    max_streams: usize,
    output_index: u32,
}

fn bounds(slot: usize, grid: bool) -> [i32; 4] {
    if !grid {
        return [0, 0, W as i32, H as i32];
    }
    let (w, h) = (W as i32 / 2, H as i32 / 2);
    let (x, y) = (slot as i32 % 2 * w, slot as i32 / 2 * h);
    [x, y, x + w, y + h]
}

impl Processor {
    fn new(dx: &Shared, fps: u32) -> Res<Self> {
        let device = dx.device.query(DEVICE)?;
        let context = dx.context.query(CONTEXT)?;
        // Progressive input and output, matching dimensions/rate, optimal speed.
        let content = [
            0, fps, 1, W as u32, H as u32, fps, 1, W as u32, H as u32, 1u32,
        ];
        let formats =
            Com::new(|p| unsafe { call!(device.0,10,content.as_ptr()=>*const u32,p=>*mut Ptr) })?;
        let mut caps = [0u32; 9];
        let mut support = 0u32;
        unsafe {
            check(call!(formats.0,9,caps.as_mut_ptr()=>*mut u32))?;
            check(call!(formats.0,8,NV12=>u32,&mut support=>*mut u32))?;
        }
        if caps[6] == 0 || support & 2 == 0 {
            return Err("No NV12 video processor".into());
        }
        let processor =
            Com::new(|p| unsafe { call!(device.0,4,formats.0=>Ptr,0=>u32,p=>*mut Ptr) })?;
        let black = [0.0f32, 0., 0., 1.];
        // D3D11_VIDEO_PROCESSOR_COLOR_SPACE: BT.709, nominal studio range.
        let color = 0x14u32;
        unsafe {
            set_state!(context.0,14,processor.0=>Ptr,0=>i32,black.as_ptr()=>*const f32);
            set_state!(context.0,15,processor.0=>Ptr,&color=>*const u32);
        }
        Ok(Self {
            device,
            context,
            formats,
            processor,
            inputs: Default::default(),
            max_streams: caps[7].min(caps[8]) as usize,
            output_index: 0,
        })
    }

    fn input(&self, dx: &Shared, format: u32) -> Res<Input> {
        let desc = TextureDesc {
            width: W as u32,
            height: H as u32,
            mips: 1,
            layers: 1,
            format,
            samples: [1, 0],
            ..Default::default()
        };
        let texture = Com::new(|p| unsafe {
            call!(dx.device.0,5,&desc=>*const TextureDesc,NIL=>Ptr,p=>*mut Ptr)
        })?;
        let view_desc = [0u32, 1, 0, 0]; // FourCC 0, Texture2D, mip 0, slice 0
        let view = Com::new(|p| unsafe {
            call!(self.device.0,8,texture.0=>Ptr,self.formats.0=>Ptr,view_desc.as_ptr()=>*const u32,p=>*mut Ptr)
        })?;
        Ok(Input {
            texture,
            view,
            format,
        })
    }
    fn compose(&mut self, dx: &Shared, output: &Com, video: &Video<'_>) -> Res<()> {
        let mut streams = [Stream::default(); 4];
        let mut n = 0;
        let grid = matches!(video, Video::Grid(_));
        for slot in 0..4 {
            let bytes = match video {
                Video::Single(bytes) if slot == 0 => *bytes,
                Video::Single(_) => break,
                Video::Grid(feeds) => match &feeds[slot] {
                    Some(f) => &f.pixels[..],
                    None => {
                        self.inputs[slot] = None;
                        continue;
                    }
                },
            };
            if n == self.max_streams {
                return Err("Insufficient D3D11 video streams".into());
            }
            let format = if bytes.len() == nv12::SIZE {
                NV12
            } else {
                BGRA
            };
            if self.inputs[slot]
                .as_ref()
                .is_none_or(|i| i.format != format)
            {
                self.inputs[slot] = Some(self.input(dx, format)?);
            }
            let input = self.inputs[slot].as_ref().unwrap();
            dx.upload(&input.texture, format, bytes)?;
            let rect = bounds(slot, grid);
            // BT.709, full RGB for BGRA, limited-range YUV for NV12.
            let color = if format == NV12 { 0x14u32 } else { 0x24u32 };
            let ctx = self.context.0;
            let vp = self.processor.0;
            unsafe {
                set_state!(ctx,27,vp=>Ptr,n as u32=>u32,0=>u32);
                set_state!(ctx,28,vp=>Ptr,n as u32=>u32,&color=>*const u32);
                set_state!(ctx,31,vp=>Ptr,n as u32=>u32,1=>i32,rect.as_ptr()=>*const i32);
                set_state!(ctx,37,vp=>Ptr,n as u32=>u32,0=>i32);
            }
            streams[n] = Stream {
                enabled: 1,
                surface: input.view.0,
                ..Default::default()
            };
            n += 1;
        }
        if n == 0 {
            return Err("Empty mosaic".into());
        }
        let view_desc = [1u32, 0, 0, 0]; // Texture2D, mip 0
        let view = Com::new(|p| unsafe {
            call!(self.device.0,9,output.0=>Ptr,self.formats.0=>Ptr,view_desc.as_ptr()=>*const u32,p=>*mut Ptr)
        })?;
        unsafe {
            check(
                call!(self.context.0,53,self.processor.0=>Ptr,view.0=>Ptr,self.output_index=>u32,n as u32=>u32,streams.as_ptr()=>*const Stream),
            )?;
        }
        self.output_index = self.output_index.wrapping_add(1);
        Ok(())
    }
}

pub(super) struct Gpu {
    pool: Pool,
    processor: Option<Processor>,
    scratch: Vec<u8>,
    _manager: Com,
    dx: Arc<Shared>,
}
impl Gpu {
    pub(super) fn new(adapter: &Adapter, input: &Attr, options: &Attr, fps: u32) -> Res<Self> {
        let dx = Shared::get(adapter)?;
        let mut token = 0u32;
        let manager = Com::new(|p| unsafe { MFCreateDXGIDeviceManager(&mut token, p) })?;
        unsafe {
            check(call!(manager.0,7,dx.device.0=>Ptr,token=>u32))?;
            check(call!(options.ptr(),27,&D3D_MANAGER=>*const Guid,manager.0=>Ptr))?;
        }
        // Newer Windows restricts MFTs to this GPU. On older Windows the
        // encoder's D3D11-aware attribute is checked after negotiation too.
        options.set(ONLY_HW, 1)?;
        let pool = Pool::create(input, Some(&manager), RENDER_TARGET | ENCODE)
            .or_else(|_| Pool::create(input, Some(&manager), RENDER_TARGET))?;
        // Some allocators create only system-memory samples. Probe before
        // opening a file so the writer can fall back without losing frames.
        let sample = pool.next()?;
        output_texture(&sample)?;
        let processor = Processor::new(&dx, fps).ok();
        Ok(Self {
            pool,
            processor,
            scratch: Vec::new(),
            _manager: manager,
            dx,
        })
    }
    pub(super) fn encode(&mut self, video: &Video<'_>) -> Res<(Com, bool)> {
        let sample = self.pool.next()?;
        let texture = output_texture(&sample)?;
        if let Video::Single(data) = video {
            if data.len() == nv12::SIZE {
                self.dx.upload(&texture, NV12, data)?;
                return Ok((sample, true));
            }
        }
        if let Some(processor) = &mut self.processor {
            if processor.compose(&self.dx, &texture, video).is_ok() {
                return Ok((sample, true));
            }
            self.processor = None;
        }
        // A driver may support encoding but not four-way composition.
        self.scratch.resize(nv12::SIZE, 0);
        let (y, uv) = self.scratch.split_at_mut(W * H);
        nv12::write(video.borrowed(), y, W, uv, W);
        self.dx.upload(&texture, NV12, &self.scratch)?;
        Ok((sample, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sdk_layouts_and_video_rectangles() {
        use std::mem::{offset_of, size_of};
        assert_eq!(size_of::<TextureDesc>(), 44);
        assert_eq!(offset_of!(Stream, surface), 32);
        assert_eq!(size_of::<Stream>(), 72);
        assert_eq!(offset_of!(AdapterDesc, luid), 296);
        assert_eq!(size_of::<AdapterDesc>(), 312);
        assert_eq!(bounds(0, false), [0, 0, 1920, 1080]);
        assert_eq!(bounds(0, true), [0, 0, 960, 540]);
        assert_eq!(bounds(1, true), [960, 0, 1920, 540]);
        assert_eq!(bounds(2, true), [0, 540, 960, 1080]);
        assert_eq!(bounds(3, true), [960, 540, 1920, 1080]);
    }

    #[test]
    fn adapter_labels_do_not_guess_vendor() {
        assert_eq!(vendor(0x10de), "NVIDIA");
        assert_eq!(vendor(0x8086), "Intel");
        assert_eq!(vendor(0x1002), "AMD");
        assert_eq!(vendor(0xffff), "DXGI");
    }

    #[test]
    #[ignore = "requires D3D11 video processor, H.264 hardware MFT and GPU readback"]
    fn d3d11_mosaic_readback() {
        let _runtime = Runtime::start().unwrap();
        let input = Attr::stream(NV12_FORMAT, 30).unwrap();
        input.set(DEFAULT_STRIDE, W as u32).unwrap();
        let adapters = adapters(H264);
        assert!(!adapters.is_empty(), "No H.264 adapter");
        let mut gpu = adapters
            .iter()
            .find_map(|adapter| Gpu::new(adapter, &input, &Attr::new().ok()?, 30).ok())
            .unwrap();
        let levels = [32, 96, 144, 222];
        let mut frames: Grid = std::array::from_fn(|i| {
            let mut pixels = vec![128; nv12::SIZE];
            pixels[..W * H].fill(levels[i]);
            Some(Arc::new(crate::engine::Frame {
                pixels,
                number: i as u64,
                at: std::time::Instant::now(),
                spare: Default::default(),
            }))
        });
        for missing in [false, true] {
            if missing {
                frames[1] = None
            }
            let (sample, processed) = gpu.encode(&Video::Grid(&frames)).unwrap();
            assert!(processed);
            let image = buffer(&sample).unwrap();
            unsafe {
                let mut data = null_mut();
                let mut size = 0u32;
                check(call!(image.0,3,&mut data=>*mut *mut u8,&mut size=>*mut u32,null_mut()=>*mut u32)).unwrap();
                let _unlock = Unlock(&image);
                assert!(!data.is_null() && size as usize >= nv12::SIZE);
                let y = std::slice::from_raw_parts(data, W * H);
                for (i, &level) in levels.iter().enumerate() {
                    let offset = (H / 4 + i / 2 * (H / 2)) * W + W / 4 + i % 2 * (W / 2);
                    let expected = if missing && i == 1 { 16 } else { level };
                    assert!(
                        y[offset].abs_diff(expected) <= 3,
                        "tile {i}, luma {}",
                        y[offset]
                    );
                }
            }
        }
    }
}
