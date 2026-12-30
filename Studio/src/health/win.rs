use std::{collections::HashMap, ffi::c_void};
type Handle = *mut c_void;
const NIL: Handle = std::ptr::null_mut();
#[repr(C)]
#[derive(Default)]
struct Memory {
    size: u32,
    faults: u32,
    peak: usize,
    rss: usize,
    rest: [usize; 6],
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(h: Handle) -> i32;
    fn GetProcessTimes(
        h: Handle,
        start: *mut u64,
        end: *mut u64,
        kernel: *mut u64,
        user: *mut u64,
    ) -> i32;
    fn K32GetProcessMemoryInfo(h: Handle, info: *mut Memory, len: u32) -> i32;
}
pub(super) fn task(pid: u32) -> Option<(f64, u64)> {
    unsafe {
        let h = OpenProcess(0x410, 0, pid);
        if h.is_null() {
            return None;
        }
        let (mut start, mut end, mut kernel, mut user) = (0, 0, 0, 0);
        let mut m = Memory {
            size: size_of::<Memory>() as u32,
            ..Default::default()
        };
        let ok = GetProcessTimes(h, &mut start, &mut end, &mut kernel, &mut user) != 0
            && K32GetProcessMemoryInfo(h, &mut m, size_of::<Memory>() as u32) != 0;
        CloseHandle(h);
        ok.then_some(((kernel + user) as f64 / 1e7, m.rss as u64))
    }
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
struct Item {
    name: *const u16,
    status: u32,
    value: f64,
}
#[link(name = "pdh")]
unsafe extern "system" {
    fn PdhOpenQueryW(source: *const u16, user: usize, q: *mut Handle) -> u32;
    fn PdhAddEnglishCounterW(q: Handle, path: *const u16, user: usize, counter: *mut Handle)
    -> u32;
    fn PdhCollectQueryData(q: Handle) -> u32;
    fn PdhGetFormattedCounterArrayW(
        c: Handle,
        fmt: u32,
        size: *mut u32,
        count: *mut u32,
        items: *mut Item,
    ) -> u32;
    fn PdhCloseQuery(q: Handle) -> u32;
}
pub(super) struct Gpu {
    query: Handle,
    counter: Handle,
    buffer: Vec<Item>,
}
impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
impl Gpu {
    pub fn new() -> Option<Self> {
        let path: Vec<u16> = r"\GPU Engine(*)\Utilization Percentage"
            .encode_utf16()
            .chain([0])
            .collect();
        unsafe {
            let mut query = NIL;
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut gpu = Self {
                query,
                counter: NIL,
                buffer: Vec::new(),
            };
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut gpu.counter) != 0 {
                return None;
            }
            PdhCollectQueryData(query);
            Some(gpu)
        }
    }
    pub fn read(&mut self) -> Option<f64> {
        const DOUBLE: u32 = 0x200;
        const MORE: u32 = 0x800007d2;
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            for _ in 0..3 {
                let mut bytes = (self.buffer.len() * size_of::<Item>()) as u32;
                let mut count = 0;
                let items = if bytes == 0 {
                    std::ptr::null_mut()
                } else {
                    self.buffer.as_mut_ptr()
                };
                let rc = PdhGetFormattedCounterArrayW(
                    self.counter,
                    DOUBLE,
                    &mut bytes,
                    &mut count,
                    items,
                );
                if rc == MORE && bytes > 0 && bytes <= 16 * 1024 * 1024 {
                    self.buffer.resize(
                        (bytes as usize).div_ceil(size_of::<Item>()),
                        Item::default(),
                    );
                    continue;
                }
                if rc != 0 || count as usize > self.buffer.len() {
                    return None;
                }
                // PDH embeds names in the same allocation after the item array.
                let begin = items as usize + count as usize * size_of::<Item>();
                let end = items as usize + self.buffer.len() * size_of::<Item>();
                let mut sums = HashMap::<String, f64>::new();
                let mut any = false;
                for item in &self.buffer[..count as usize] {
                    let addr = item.name as usize;
                    if item.status > 1
                        || !item.value.is_finite()
                        || addr < begin
                        || addr >= end
                        || addr % 2 != 0
                    {
                        continue;
                    }
                    any = true;
                    if item.value <= 0. {
                        continue;
                    }
                    let raw = std::slice::from_raw_parts(item.name, ((end - addr) / 2).min(512));
                    let Some(len) = raw.iter().position(|u| *u == 0) else {
                        continue;
                    };
                    let name = String::from_utf16_lossy(&raw[..len]);
                    let Some((_, id)) = name.split_once("_luid_") else {
                        continue;
                    };
                    *sums.entry(id.split('#').next()?.to_owned()).or_default() += item.value;
                }
                return any.then(|| sums.into_values().fold(0., f64::max).min(100.));
            }
            None
        }
    }
}
