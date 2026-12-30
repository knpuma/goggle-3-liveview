use std::ffi::{c_char, c_void};
type Ref = *const c_void;
const NIL: Ref = std::ptr::null();
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> Ref;
    fn IOServiceGetMatchingServices(port: u32, dict: Ref, iterator: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IORegistryEntryCreateCFProperty(entry: u32, key: Ref, allocator: Ref, options: u32) -> Ref;
    fn IOObjectRelease(entry: u32) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(alloc: Ref, text: *const c_char, encoding: u32) -> Ref;
    fn CFRelease(obj: Ref);
    fn CFGetTypeID(obj: Ref) -> usize;
    fn CFDictionaryGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFDictionaryGetValue(dict: *mut c_void, key: *mut c_void) -> *mut c_void;
    fn CFNumberGetValue(n: Ref, kind: isize, value: *mut c_void) -> u8;
}
#[repr(C)]
struct Timebase {
    numer: u32,
    denom: u32,
}
unsafe extern "C" {
    fn mach_timebase_info(info: *mut Timebase) -> i32;
}
pub(super) fn task(pid: u32) -> Option<(f64, u64)> {
    unsafe {
        let mut t = std::mem::MaybeUninit::<libc::proc_taskinfo>::uninit();
        let bytes = std::mem::size_of::<libc::proc_taskinfo>() as i32;
        if libc::proc_pidinfo(
            pid as i32,
            libc::PROC_PIDTASKINFO,
            0,
            t.as_mut_ptr().cast(),
            bytes,
        ) != bytes
        {
            return None;
        }
        let t = t.assume_init();
        let mut tb = Timebase { numer: 0, denom: 0 };
        if mach_timebase_info(&mut tb) != 0 || tb.denom == 0 {
            return None;
        }
        let seconds = (t.pti_total_user + t.pti_total_system) as f64 * tb.numer as f64
            / tb.denom as f64
            / 1e9;
        Some((seconds, t.pti_resident_size))
    }
}
pub(super) struct Gpu {
    stats: Ref,
    key: Ref,
}
impl Gpu {
    pub fn new() -> Option<Self> {
        unsafe {
            let g = Self {
                stats: CFStringCreateWithCString(
                    NIL,
                    c"PerformanceStatistics".as_ptr(),
                    0x08000100,
                ),
                key: CFStringCreateWithCString(NIL, c"Device Utilization %".as_ptr(), 0x08000100),
            };
            (!g.stats.is_null() && !g.key.is_null()).then_some(g)
        }
    }
    pub fn read(&mut self) -> Option<f64> {
        // Driver properties are optional. Never report missing counters as 0%.
        unsafe {
            let dict = IOServiceMatching(c"IOAccelerator".as_ptr());
            let mut it = 0;
            if dict.is_null() || IOServiceGetMatchingServices(0, dict, &mut it) != 0 {
                return None;
            }
            let mut best: Option<f64> = None;
            loop {
                let dev = IOIteratorNext(it);
                if dev == 0 {
                    break;
                }
                let stats = IORegistryEntryCreateCFProperty(dev, self.stats, NIL, 0);
                IOObjectRelease(dev);
                if !stats.is_null() {
                    if CFGetTypeID(stats) == CFDictionaryGetTypeID() {
                        let n = CFDictionaryGetValue(stats.cast_mut(), self.key.cast_mut());
                        let mut v = 0.;
                        if !n.is_null()
                            && CFGetTypeID(n) == CFNumberGetTypeID()
                            && CFNumberGetValue(n, 6, (&mut v as *mut f64).cast()) != 0
                            && (0.0..=100.0).contains(&v)
                        {
                            best = Some(best.unwrap_or(0.).max(v));
                        }
                    }
                    CFRelease(stats);
                }
            }
            IOObjectRelease(it);
            best
        }
    }
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            for r in [self.key, self.stats] {
                if !r.is_null() {
                    CFRelease(r)
                }
            }
        }
    }
}
