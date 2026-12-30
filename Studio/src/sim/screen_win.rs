//! SimView capture for x64 and ARM64. A window is always a WGC window
//! item, never a crop of the desktop. Free-threaded events only wake the
//! sender. All Direct3D work and WinRT teardown stay on its original thread.
use super::{Fault, codec::Surface};
use std::{
    cell::{Cell, RefCell},
    marker::PhantomData,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureItem,
            GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{E_ACCESSDENIED, HMODULE, HWND, LPARAM, POINT, RECT},
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAP_READ,
                D3D11_MAPPED_SUBRESOURCE, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
                D3D11_USAGE_STAGING, D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext,
                ID3D11Multithread, ID3D11Texture2D,
            },
            Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
            Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
        UI::WindowsAndMessaging::{
            EnumWindows, GetClientRect, GetShellWindow, GetWindowTextW, GetWindowThreadProcessId,
            IsIconic, IsWindow, IsWindowVisible,
        },
    },
    core::{BOOL, Error, IInspectable, Interface, factory},
};

const W: usize = 1920;
const H: usize = 1080;
const FORMAT: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;
const BUFFERS: i32 = 2;

fn fault(error: Error) -> Fault {
    if error.code() == E_ACCESSDENIED {
        Fault::Permission
    } else {
        Fault::Source
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: usize,
    pub pid: i32,
    pub name: String,
}

fn visible_owner(hwnd: HWND) -> Option<i32> {
    unsafe {
        let mut pid = 0;
        if hwnd.0.is_null()
            || !IsWindow(Some(hwnd)).as_bool()
            || GetWindowThreadProcessId(hwnd, Some(&mut pid)) == 0
            || pid == 0
            || pid == std::process::id()
            || hwnd == GetShellWindow()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
        {
            return None;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            std::ptr::from_mut(&mut cloaked).cast(),
            4,
        )
        .ok()?;
        let mut rect = RECT::default();
        GetClientRect(hwnd, &mut rect).ok()?;
        (cloaked == 0 && rect.right > rect.left && rect.bottom > rect.top).then_some(pid as i32)
    }
}

impl Window {
    fn checked_handle(&self) -> Result<HWND, Fault> {
        let hwnd = HWND(self.id as _);
        if visible_owner(hwnd) != Some(self.pid) {
            return Err(Fault::Source);
        }
        Ok(hwnd)
    }
}

pub fn windows() -> Result<Vec<Window>, Fault> {
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        // EnumWindows calls synchronously, on this thread, while the Vec lives.
        unsafe { (*(data.0 as *mut Vec<HWND>)).push(hwnd) };
        BOOL(1)
    }
    let mut handles = Vec::<HWND>::new();
    unsafe {
        EnumWindows(
            Some(collect),
            LPARAM(std::ptr::from_mut(&mut handles) as isize),
        )
    }
    .map_err(fault)?;
    let mut out = Vec::new();
    for hwnd in handles {
        let Some(pid) = visible_owner(hwnd) else {
            continue;
        };
        let mut title = [0u16; 512];
        let count = unsafe { GetWindowTextW(hwnd, &mut title) };
        if count <= 0 {
            continue;
        }
        let name = String::from_utf16_lossy(&title[..count as usize]);
        let name = name.trim();
        if !name.is_empty() {
            out.push(Window {
                id: hwnd.0 as usize,
                pid,
                name: name.into(),
            });
        }
    }
    out.sort_by_cached_key(|w| w.name.to_lowercase());
    Ok(out)
}

struct Apartment(PhantomData<Rc<()>>);
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn capture_item(source: Option<&Window>) -> Result<GraphicsCaptureItem, Fault> {
    let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>().map_err(fault)?;
    unsafe {
        match source {
            Some(window) => {
                let item = interop
                    .CreateForWindow(window.checked_handle()?)
                    .map_err(fault)?;
                // Check ownership on both sides of item creation in case the
                // selected process exited while the user was connecting.
                window.checked_handle()?;
                Ok(item)
            }
            None => {
                let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
                if monitor.0.is_null() {
                    return Err(Fault::Source);
                }
                interop.CreateForMonitor(monitor).map_err(fault)
            }
        }
    }
}

struct Device {
    native: ID3D11Device,
    context: ID3D11DeviceContext,
    capture: IDirect3DDevice,
    staging: RefCell<Option<ID3D11Texture2D>>,
}
impl Device {
    fn new(driver: D3D_DRIVER_TYPE) -> Result<Self, Fault> {
        unsafe {
            let (mut native, mut context) = (None, None);
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut native),
                None,
                Some(&mut context),
            )
            .map_err(fault)?;
            let native = native.ok_or(Fault::Source)?;
            let context = context.ok_or(Fault::Source)?;
            let multithread: ID3D11Multithread = context.cast().map_err(fault)?;
            let _ = multithread.SetMultithreadProtected(true);
            let dxgi: IDXGIDevice = native.cast().map_err(fault)?;
            let capture = CreateDirect3D11DeviceFromDXGIDevice(&dxgi)
                .and_then(|d| d.cast())
                .map_err(fault)?;
            Ok(Self {
                native,
                context,
                capture,
                staging: RefCell::new(None),
            })
        }
    }

    fn read(&self, frame: &Direct3D11CaptureFrame, size: SizeInt32) -> Result<Surface, Fault> {
        let surface: IDirect3DDxgiInterfaceAccess =
            frame.Surface().and_then(|s| s.cast()).map_err(fault)?;
        unsafe {
            let texture: ID3D11Texture2D = surface.GetInterface().map_err(fault)?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            texture.GetDesc(&mut desc);
            if desc.Width != size.Width as u32
                || desc.Height != size.Height as u32
                || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                || desc.SampleDesc.Count != 1
                || desc.ArraySize != 1
                || desc.MipLevels != 1
            {
                return Err(Fault::Source);
            }

            // Reuse a single CPU-readable texture until the capture is resized.
            let mut slot = self.staging.borrow_mut();
            if slot.is_none() {
                desc.Usage = D3D11_USAGE_STAGING;
                desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                desc.BindFlags = 0;
                desc.MiscFlags = 0;
                self.native
                    .CreateTexture2D(&desc, None, Some(&mut *slot))
                    .map_err(fault)?;
            }
            let staging = slot.as_ref().ok_or(Fault::Source)?;
            self.context.CopyResource(staging, &texture);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(fault)?;
            let _map = ReadLock(&self.context, staging);
            let (w, h) = dimensions(size)?;
            let pitch = mapped.RowPitch as usize;
            if mapped.pData.is_null() || pitch < 4 * w || pitch > (isize::MAX as usize) / h {
                return Err(Fault::Source);
            }
            // Never read trailing padding past the last scanline.
            let data =
                std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * (h - 1) + w * 4);
            Ok(Surface {
                bgra: fit(data, pitch, w, h)?,
            })
        }
    }
}

struct ReadLock<'a>(&'a ID3D11DeviceContext, &'a ID3D11Texture2D);
impl Drop for ReadLock<'_> {
    fn drop(&mut self) {
        unsafe { self.0.Unmap(self.1, 0) }
    }
}

fn dimensions(size: SizeInt32) -> Result<(usize, usize), Fault> {
    let (w, h) = (size.Width, size.Height);
    if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) || w as i64 * h as i64 > 8192 * 4320 {
        return Err(Fault::Source);
    }
    Ok((w as usize, h as usize))
}

fn fit(src: &[u8], pitch: usize, w: usize, h: usize) -> Result<Vec<u8>, Fault> {
    if w == 0
        || h == 0
        || w > 16384
        || h > 16384
        || pitch < w * 4
        || src.len() < w * 4
        || (h - 1) > (src.len() - w * 4) / pitch
    {
        return Err(Fault::Source);
    }
    if w == W && h == H && pitch == W * 4 {
        return Ok(src[..W * H * 4].to_vec());
    }
    let (ow, oh) = if w * H >= h * W {
        (W, ((h * W + w / 2) / w).max(1))
    } else {
        (((w * H + h / 2) / h).max(1), H)
    };
    let left = (W - ow) / 2 * 4;
    let top = (H - oh) / 2;
    let mut out = vec![0; W * H * 4];
    if ow != W || oh != H {
        for p in out.chunks_exact_mut(4) {
            p[3] = 255;
        }
    }
    // Nearest source pixel at each destination pixel centre. Retain the
    // original aspect ratio and never include source-row padding.
    let mut columns = [0usize; W];
    for (x, col) in columns[..ow].iter_mut().enumerate() {
        *col = (2 * x + 1) * w / (2 * ow) * 4;
    }
    let mut previous = None;
    for y in 0..oh {
        let sy = (2 * y + 1) * h / (2 * oh);
        let at = (top + y) * W * 4 + left;
        if previous == Some(sy) {
            out.copy_within(at - W * 4..at - W * 4 + ow * 4, at);
            continue;
        }
        previous = Some(sy);
        let row = &src[pitch * sy..pitch * sy + w * 4];
        let dst = &mut out[at..at + ow * 4];
        if w == ow {
            dst.copy_from_slice(row);
        } else {
            for (p, &x) in dst.chunks_exact_mut(4).zip(&columns) {
                p.copy_from_slice(&row[x..x + 4]);
            }
        }
    }
    Ok(out)
}

struct Frame(Direct3D11CaptureFrame);
impl Drop for Frame {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

pub struct Screen {
    source: Option<Window>,
    item: GraphicsCaptureItem,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    device: Device,
    size: Cell<SizeInt32>,
    closed: Arc<AtomicBool>,
    ready: Receiver<()>,
    arrived_token: Option<i64>,
    closed_token: Option<i64>,
    next: Cell<Instant>,
    period: Duration,
    skipped: Cell<u64>,
    // Drop COM references before balancing RoInitialize on the sender thread.
    _apartment: Apartment,
}

impl Screen {
    pub fn start(source: Option<&Window>, fps: i32, cursor: bool) -> Result<Self, Fault> {
        if !(1..=240).contains(&fps) {
            return Err(Fault::Source);
        }
        unsafe { RoInitialize(RO_INIT_MULTITHREADED).map_err(fault)? };
        let apartment = Apartment(PhantomData);
        if !GraphicsCaptureSession::IsSupported().map_err(fault)? {
            return Err(Fault::Source);
        }
        let item = capture_item(source)?;
        let size = item.Size().map_err(fault)?;
        dimensions(size)?;
        let device =
            Device::new(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| Device::new(D3D_DRIVER_TYPE_WARP))?;
        let pool =
            Direct3D11CaptureFramePool::CreateFreeThreaded(&device.capture, FORMAT, BUFFERS, size)
                .map_err(fault)?;
        let session = pool.CreateCaptureSession(&item).map_err(fault)?;
        let (wake, ready) = mpsc::sync_channel(1);
        let closed = Arc::new(AtomicBool::new(false));
        let mut screen = Self {
            source: source.cloned(),
            item,
            session,
            pool,
            device,
            size: Cell::new(size),
            closed: closed.clone(),
            ready,
            arrived_token: None,
            closed_token: None,
            period: Duration::from_secs_f64(1.0 / fps as f64),
            next: Cell::new(Instant::now()),
            skipped: Cell::default(),
            _apartment: apartment,
        };
        screen.closed_token = Some(
            screen
                .item
                .Closed(
                    &TypedEventHandler::<GraphicsCaptureItem, IInspectable>::new(move |_, _| {
                        closed.store(true, Ordering::Release);
                        Ok(())
                    }),
                )
                .map_err(fault)?,
        );
        screen.arrived_token = Some(
            screen
                .pool
                .FrameArrived(
                    &TypedEventHandler::<Direct3D11CaptureFramePool, IInspectable>::new(
                        move |_, _| {
                            let _ = wake.try_send(());
                            Ok(())
                        },
                    ),
                )
                .map_err(fault)?,
        );
        screen
            .session
            .SetIsCursorCaptureEnabled(cursor)
            .map_err(fault)?;
        // Newer Windows versions can throttle at the producer. Older ones
        // still use the same local time budget and two-buffer upper bound.
        let _ = screen.session.SetMinUpdateInterval(TimeSpan {
            Duration: 10_000_000 / i64::from(fps),
        });
        if source.is_some() {
            // Previous API versions already capture only the item itself.
            let _ = screen.session.SetIncludeSecondaryWindows(false);
        }
        screen.check_source()?;
        screen.session.StartCapture().map_err(fault)?;
        Ok(screen)
    }

    fn check_source(&self) -> Result<(), Fault> {
        if self.closed.load(Ordering::Acquire) {
            return Err(Fault::Source);
        }
        if let Some(window) = &self.source {
            window.checked_handle()?;
        }
        Ok(())
    }

    pub fn frame(&self) -> Result<Option<Surface>, Fault> {
        self.check_source()?;
        // Bound each wait so cancellation, encoder output and USB servicing
        // remain responsive even when the captured content is stationary.
        let limit = Duration::from_millis(6);
        if let Some(wait) = self.next.get().checked_duration_since(Instant::now()) {
            std::thread::sleep(wait.min(limit));
            return Ok(None);
        }
        match self.ready.recv_timeout(limit) {
            Ok(()) => (),
            Err(mpsc::RecvTimeoutError::Timeout) => return Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err(Fault::Source),
        }
        let mut latest = None;
        for _ in 0..BUFFERS {
            match self.pool.TryGetNextFrame() {
                Ok(f) => {
                    if latest.replace(Frame(f)).is_some() {
                        self.skipped.set(self.skipped.get() + 1);
                    }
                }
                // windows-rs represents a successful null WinRT result with
                // Error::empty(). Coalesced callbacks can leave one stale wake.
                Err(e) if e.code() == Error::empty().code() => break,
                Err(e) => return Err(fault(e)),
            }
        }
        let Some(frame) = latest else { return Ok(None) };
        let size = frame.0.ContentSize().map_err(fault)?;
        dimensions(size)?;
        if size != self.size.get() {
            // Pixels outside ContentSize are undefined. Return the checked-out
            // texture before rebuilding the pool. Never send a clipped frame.
            drop(frame);
            self.device.staging.borrow_mut().take();
            self.pool
                .Recreate(&self.device.capture, FORMAT, BUFFERS, size)
                .map_err(fault)?;
            self.size.set(size);
            self.skipped.set(self.skipped.get() + 1);
            return Ok(None);
        }
        let now = Instant::now();
        self.next.set((self.next.get() + self.period).max(now));
        let surface = self.device.read(&frame.0, size)?;
        drop(frame);
        self.check_source()?;
        Ok(Some(surface))
    }

    pub fn dropped(&self) -> u64 {
        self.skipped.replace(0)
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        if let Some(t) = self.arrived_token.take() {
            let _ = self.pool.RemoveFrameArrived(t);
        }
        if let Some(t) = self.closed_token.take() {
            let _ = self.item.RemoveClosed(t);
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fit_rgb_rows_without_padding_or_distortion() {
        let src = [
            1, 2, 3, 255, 4, 5, 6, 255, 99, 99, 99, 99, 7, 8, 9, 255, 10, 11, 12, 255,
        ];
        let image = fit(&src, 12, 2, 2).unwrap();
        assert_eq!(image.len(), W * H * 4);
        let pixel = |x: usize, y: usize| &image[(y * W + x) * 4..(y * W + x + 1) * 4];
        assert_eq!(pixel(419, 0), [0, 0, 0, 255]);
        assert_eq!(pixel(420, 0), [1, 2, 3, 255]);
        assert_eq!(pixel(1499, 0), [4, 5, 6, 255]);
        assert_eq!(pixel(420, 1079), [7, 8, 9, 255]);
        assert_eq!(pixel(1499, 1079), [10, 11, 12, 255]);
        assert_eq!(pixel(1500, 1079), [0, 0, 0, 255]);
    }

    #[test]
    fn widescreen_has_bars_and_exact_hd_does_not_change() {
        let src = [223u8; 16];
        let image = fit(&src, 16, 4, 1).unwrap();
        assert_eq!(&image[299 * W * 4..299 * W * 4 + 4], [0, 0, 0, 255]);
        assert_eq!(&image[300 * W * 4..300 * W * 4 + 4], [223; 4]);
        assert_eq!(&image[780 * W * 4..780 * W * 4 + 4], [0, 0, 0, 255]);
        let hd = vec![237u8; W * H * 4];
        assert!(fit(&hd, W * 4, W, H).unwrap() == hd);
    }

    #[test]
    fn reject_empty_overflow_and_partial_input() {
        assert!(fit(&[0; 16], 4, 2, 2).is_err());
        assert!(fit(&[0; 15], 8, 2, 2).is_err());
        assert!(fit(&[0; 16], usize::MAX, 2, 2).is_err());
        assert!(fit(&[], 0, 0, 0).is_err());
        assert!(
            dimensions(SizeInt32 {
                Width: -1,
                Height: 2160
            })
            .is_err()
        );
        assert!(
            dimensions(SizeInt32 {
                Width: 16384,
                Height: 16384
            })
            .is_err()
        );
    }

    #[test]
    fn stale_window_is_never_reinterpreted_as_desktop() {
        let stale = Window {
            id: 0,
            pid: 0,
            name: "Closed".into(),
        };
        assert!(matches!(stale.checked_handle(), Err(Fault::Source)));
        assert!(Screen::start(Some(&stale), 0, false).is_err());
    }
}
