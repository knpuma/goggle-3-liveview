use super::{
    Fault,
    codec::{CFRetain, CMSampleBufferGetImageBuffer, NV12, Obj, Surface, Time},
};
use block2::RcBlock;
use objc2::{
    AnyThread, DefinedClass, class, define_class, extern_protocol, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject},
};
use std::{
    ffi::CStr,
    ptr::null_mut,
    sync::{
        Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    time::Duration,
};
#[link(name = "ScreenCaptureKit", kind = "framework")]
unsafe extern "C" {
    static SCStreamFrameInfoStatus: Obj;
}
#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMSampleBufferDataIsReady(sample: Obj) -> u8;
    fn CMSampleBufferGetSampleAttachmentsArray(sample: Obj, create: u8) -> Obj;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(a: Obj) -> isize;
    fn CFArrayGetValueAtIndex(a: Obj, i: isize) -> Obj;
    fn CFDictionaryGetValue(d: Obj, k: Obj) -> Obj;
    fn CFNumberGetValue(n: *const std::ffi::c_void, t: isize, out: *mut std::ffi::c_void) -> u8;
}
fn complete(sample: Obj) -> bool {
    unsafe {
        if CMSampleBufferDataIsReady(sample) == 0 {
            return false;
        }
        let info = CMSampleBufferGetSampleAttachmentsArray(sample, 0);
        if info.is_null() || CFArrayGetCount(info) == 0 {
            return false;
        }
        let entry = CFArrayGetValueAtIndex(info, 0);
        if entry.is_null() {
            return false;
        }
        let status = CFDictionaryGetValue(entry, SCStreamFrameInfoStatus);
        let mut value = -1;
        !status.is_null() && CFNumberGetValue(status, 3, (&raw mut value).cast()) != 0 && value == 0
    }
}
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

type Id = *mut AnyObject;
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: u32,
    pub pid: i32,
    pub name: String,
}

// SCShareableContent is an immutable snapshot. Hold exactly one retain across
// the async callback so a timeout also releases a late reply.
struct Snapshot(Retained<AnyObject>);
unsafe impl Send for Snapshot {}
fn snapshot() -> Result<Snapshot, Fault> {
    if !unsafe { CGPreflightScreenCaptureAccess() || CGRequestScreenCaptureAccess() } {
        return Err(Fault::Permission);
    }
    let (tx, rx) = mpsc::channel();
    let done = RcBlock::new(move |result: Id, _error: Id| {
        let _ = tx.send(unsafe { Retained::retain(result) }.map(Snapshot));
    });
    unsafe {
        let _: () = msg_send![class!(SCShareableContent),getShareableContentExcludingDesktopWindows:true,onScreenWindowsOnly:true,completionHandler:&*done];
    }
    rx.recv_timeout(Duration::from_secs(8))
        .ok()
        .flatten()
        .ok_or(Fault::Permission)
}
fn objects(array: &AnyObject) -> impl Iterator<Item = &AnyObject> {
    let n: usize = unsafe { msg_send![array, count] };
    (0..n).filter_map(move |i| unsafe {
        let obj: Id = msg_send![array,objectAtIndex:i];
        obj.as_ref()
    })
}
fn string(s: Id) -> String {
    unsafe {
        if s.is_null() {
            return String::new();
        }
        let p: *const std::ffi::c_char = msg_send![s, UTF8String];
        if p.is_null() {
            return String::new();
        }
        CStr::from_ptr(p).to_string_lossy().into_owned()
    }
}
fn window(w: &AnyObject) -> Option<Window> {
    unsafe {
        let layer: isize = msg_send![w, windowLayer];
        let app: Id = msg_send![w, owningApplication];
        if layer != 0 || app.is_null() {
            return None;
        }
        let pid: i32 = msg_send![app, processID];
        if pid == std::process::id() as i32 {
            return None;
        }
        let id: u32 = msg_send![w, windowID];
        let name = string(msg_send![app, applicationName]);
        let title = string(msg_send![w, title]);
        if name.is_empty() {
            return None;
        }
        Some(Window {
            id,
            pid,
            name: if title.is_empty() || name == title {
                name
            } else {
                format!("{name} · {title}")
            },
        })
    }
}
pub fn windows() -> Result<Vec<Window>, Fault> {
    objc2::rc::autoreleasepool(|_| {
        let content = snapshot()?;
        let items: Retained<AnyObject> = unsafe { msg_send![&*content.0, windows] };
        let mut entries: Vec<_> = objects(&items).filter_map(window).collect();
        entries.sort_unstable_by_key(|w| w.name.to_lowercase());
        Ok(entries)
    })
}
fn filter(source: Option<&Window>) -> Result<Retained<AnyObject>, Fault> {
    let content = snapshot()?;
    unsafe {
        if let Some(selected) = source {
            let items: Retained<AnyObject> = msg_send![&*content.0, windows];
            let target = objects(&items)
                .find(|o| window(o).is_some_and(|w| w.pid == selected.pid && w.id == selected.id))
                .ok_or(Fault::Source)?;
            Ok(
                msg_send![msg_send![class!(SCContentFilter),alloc],initWithDesktopIndependentWindow:target],
            )
        } else {
            let items: Retained<AnyObject> = msg_send![&*content.0, displays];
            let display = objects(&items)
                .find(|d| {
                    let id: u32 = msg_send![*d, displayID];
                    id == CGMainDisplayID()
                })
                .ok_or(Fault::Source)?;
            let excluded: Retained<AnyObject> = msg_send![class!(NSArray), new];
            Ok(
                msg_send![msg_send![class!(SCContentFilter),alloc],initWithDisplay:display,excludingWindows:&*excluded],
            )
        }
    }
}
extern_protocol!(
    unsafe trait SCStreamOutput {}
);
extern_protocol!(
    unsafe trait SCStreamDelegate {}
);
// Keep exactly the latest unsent surface. A temporary stall cannot build
// a backlog of old frames or keep the ScreenCaptureKit producer waiting.
struct Sink {
    latest: Mutex<Option<Surface>>,
    ready: Condvar,
    replaced: AtomicU64,
    failed: mpsc::Sender<()>,
}
define_class!(
    #[unsafe(super=NSObject)]
    #[name = "FPVStudioSimCapture"]
    #[ivars=Sink]
    struct Output;
    unsafe impl SCStreamOutput for Output {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn did_output(&self, _stream: Id, sample: Obj, kind: isize) {
            if kind != 0 || sample.is_null() || !complete(sample) {
                return;
            }
            unsafe {
                let p = CMSampleBufferGetImageBuffer(sample);
                if !p.is_null() {
                    let sink = self.ivars();
                    if let Ok(mut next) = sink.latest.try_lock() {
                        let previous = next.replace(Surface(CFRetain(p)));
                        drop(next);
                        sink.ready.notify_one();
                        if previous.is_some() {
                            sink.replaced.fetch_add(1, Ordering::Relaxed);
                        }
                    } else {
                        sink.replaced.fetch_add(1, Ordering::Relaxed);
                    }
                }
            }
        }
    }
    unsafe impl SCStreamDelegate for Output {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: Id, _error: Id) {
            let _ = self.ivars().failed.send(());
        }
    }
);
fn config(fps: i32, cursor: bool) -> Retained<AnyObject> {
    unsafe {
        let c: Retained<AnyObject> = msg_send![class!(SCStreamConfiguration), new];
        let _: () = msg_send![&*c,setWidth:1920usize];
        let _: () = msg_send![&*c,setHeight:1080usize];
        let _: () = msg_send![&*c,setQueueDepth:3isize];
        let _: () = msg_send![&*c,setPixelFormat:NV12];
        let _: () = msg_send![&*c,setShowsCursor:cursor];
        let _: () = msg_send![&*c,setPreservesAspectRatio:true];
        let _: () = msg_send![&*c,setScalesToFit:true];
        let _: () = msg_send![&*c,setMinimumFrameInterval:Time::new(1,fps)];
        c
    }
}
pub struct Screen {
    stream: Retained<AnyObject>,
    out: Retained<Output>,
    failed: Receiver<()>,
}
impl Screen {
    pub fn start(source: Option<&Window>, fps: i32, cursor: bool) -> Result<Self, Fault> {
        objc2::rc::autoreleasepool(|_| unsafe {
            let filter = filter(source)?;
            let cfg = config(fps, cursor);

            let (stopped, failed) = mpsc::channel();
            let sink = Output::alloc().set_ivars(Sink {
                latest: Mutex::default(),
                ready: Condvar::default(),
                replaced: AtomicU64::default(),
                failed: stopped,
            });
            let out: Retained<Output> = msg_send![super(sink), init];
            let stream: Retained<AnyObject> = msg_send![msg_send![class!(SCStream),alloc],initWithFilter:&*filter,configuration:&*cfg,delegate:&*out];
            let ok: bool = msg_send![&*stream,addStreamOutput:&*out,type:0isize,sampleHandlerQueue:null_mut::<AnyObject>(),error:null_mut::<Id>()];
            if !ok {
                return Err(Fault::Source);
            }
            let result = Self {
                stream,
                out,
                failed,
            };
            let (tx, rx) = mpsc::channel();
            let done = RcBlock::new(move |e: Id| {
                let _ = tx.send(e.is_null());
            });
            let _: () = msg_send![&*result.stream,startCaptureWithCompletionHandler:&*done];
            if rx.recv_timeout(Duration::from_secs(6)) != Ok(true) {
                return Err(Fault::Source);
            }
            Ok(result)
        })
    }
    pub fn frame(&self) -> Result<Option<Surface>, Fault> {
        if self.failed.try_recv().is_ok() {
            return Err(Fault::Source);
        }
        let sink = self.out.ivars();
        let mut next = sink.latest.lock().map_err(|_| Fault::Source)?;
        if next.is_none() {
            next = sink
                .ready
                .wait_timeout(next, Duration::from_millis(6))
                .map_err(|_| Fault::Source)?
                .0;
        }
        Ok(next.take())
    }
    pub fn dropped(&self) -> u64 {
        self.out.ivars().replaced.swap(0, Ordering::Relaxed)
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        objc2::rc::autoreleasepool(|_| unsafe {
            let done = RcBlock::new(|_: Id| {});
            let _: () = msg_send![&*self.stream,stopCaptureWithCompletionHandler:&*done];
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn capture_configuration() {
        use super::*;
        objc2::rc::autoreleasepool(|_| unsafe {
            let cfg = config(60, true);
            let width: usize = msg_send![&*cfg, width];
            assert_eq!(width, 1920);
            let speed: Time = msg_send![&*cfg, minimumFrameInterval];
            assert_eq!(speed.scale, 60);
            let _ = Output::alloc();
        });
    }
}
#[test]
fn validate_capture_abi_without_screen_permission() {
    use objc2::{class, runtime::Bool, sel};
    class!(SCStream)
        .verify_sel::<(Id, isize, Id, *mut Id), Bool>(
            sel!(addStreamOutput:type:sampleHandlerQueue:error:),
        )
        .unwrap();
    class!(SCStream)
        .verify_sel::<(Id, Id, Id), Id>(sel!(initWithFilter:configuration:delegate:))
        .unwrap();
    class!(SCStream)
        .verify_sel::<(&block2::Block<dyn Fn(Id)>,), ()>(sel!(startCaptureWithCompletionHandler:))
        .unwrap();
    class!(SCShareableContent)
        .metaclass()
        .verify_sel::<(Bool, Bool, &block2::Block<dyn Fn(Id, Id)>), ()>(
            sel!(getShareableContentExcludingDesktopWindows:onScreenWindowsOnly:completionHandler:),
        )
        .unwrap();
    class!(SCContentFilter)
        .verify_sel::<(Id,), Id>(sel!(initWithDesktopIndependentWindow:))
        .unwrap();
    class!(SCContentFilter)
        .verify_sel::<(Id, Id), Id>(sel!(initWithDisplay:excludingWindows:))
        .unwrap();
    class!(SCWindow)
        .verify_sel::<(), isize>(sel!(windowLayer))
        .unwrap();
    class!(SCWindow)
        .verify_sel::<(), u32>(sel!(windowID))
        .unwrap();
    class!(SCRunningApplication)
        .verify_sel::<(), i32>(sel!(processID))
        .unwrap();
}
