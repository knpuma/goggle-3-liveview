use super::*;
use std::ffi::{CStr, c_char, c_void};
use std::os::fd::AsRawFd;
#[path = "rndis.rs"]
mod rndis;
type CF = *const c_void;
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(class: *const c_char) -> CF;
    fn IOServiceGetMatchingServices(port: u32, matching: CF, iterator: *mut u32) -> i32;
    fn IOIteratorNext(iterator: u32) -> u32;
    fn IORegistryEntryGetRegistryEntryID(service: u32, id: *mut u64) -> i32;
    fn IORegistryEntryCreateCFProperty(service: u32, key: CF, allocator: CF, options: u32) -> CF;
    fn IOObjectRelease(service: u32) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: CF, value: *const c_char, encoding: u32) -> CF;
    fn CFGetTypeID(object: CF) -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFNumberGetValue(object: CF, kind: isize, value: *mut c_void) -> u8;
    fn CFRelease(object: CF);
}

fn property(service: u32, key: &CStr) -> Option<i64> {
    // IOKit properties have dynamic CF types. Retain only the numeric value.
    unsafe {
        let null = std::ptr::null();
        let k = CFStringCreateWithCString(null, key.as_ptr(), 0x08000100);
        if k.is_null() {
            return None;
        }
        let p = IORegistryEntryCreateCFProperty(service, k, null, 0);
        CFRelease(k);
        if p.is_null() {
            return None;
        }
        let mut v = 0i64;
        let ok = CFGetTypeID(p) == CFNumberGetTypeID()
            && CFNumberGetValue(p, 4, (&raw mut v).cast()) != 0;
        CFRelease(p);
        ok.then_some(v)
    }
}
pub(super) fn devices() -> Vec<(String, String)> {
    let mut list = Vec::new();
    unsafe {
        let mut it = 0;
        let matching = IOServiceMatching(c"IOUSBHostInterface".as_ptr());
        if matching.is_null() || IOServiceGetMatchingServices(0, matching, &mut it) != 0 {
            return list;
        }
        loop {
            let svc = IOIteratorNext(it);
            if svc == 0 {
                break;
            }
            let mut id = 0;
            if property(svc, c"idVendor") == Some(0x2ca3)
                && property(svc, c"idProduct") == Some(0x20)
                && property(svc, c"bInterfaceNumber") == Some(1)
                && IORegistryEntryGetRegistryEntryID(svc, &mut id) == 0
                && id != 0
            {
                let location = property(svc, c"locationID").unwrap_or(id as i64) as u32;
                list.push((format!("dji:{id}"), format!("DJI USB · {location:08X}")));
            }
            IOObjectRelease(svc);
        }
        IOObjectRelease(it);
    }
    list.sort_by(|a, b| a.1.cmp(&b.1));
    list
}

pub(super) fn adapters() -> Vec<(String, String)> {
    let mut list = Vec::new();
    // Only the active Ethernet/Wi-Fi interfaces carrying private IPv4.
    unsafe {
        let mut head = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return list;
        }
        let mut entry = head;
        while !entry.is_null() {
            let iface = &*entry;
            entry = iface.ifa_next;
            if iface.ifa_addr.is_null()
                || iface.ifa_name.is_null()
                || (*iface.ifa_addr).sa_family as i32 != libc::AF_INET
                || iface.ifa_flags & libc::IFF_UP as u32 == 0
            {
                continue;
            }
            let ip = Ipv4Addr::from(
                (*iface.ifa_addr.cast::<libc::sockaddr_in>())
                    .sin_addr
                    .s_addr
                    .to_ne_bytes(),
            );
            let name = CStr::from_ptr(iface.ifa_name).to_string_lossy();
            if name.starts_with("en") && ip.is_private() {
                list.push((name.to_string(), format!("{name} · {ip}")))
            }
        }
        libc::freeifaddrs(head);
    }
    list.sort();
    list.dedup_by(|a, b| a.0 == b.0);
    list
}
pub(super) fn pin(socket: &Socket, id: &str) -> io::Result<()> {
    if !adapters().iter().any(|a| a.0 == id) {
        return Err(invalid("Wi-Fi adapter unavailable"));
    }
    let name = std::ffi::CString::new(id)?;
    unsafe {
        let index = libc::if_nametoindex(name.as_ptr());
        if index == 0
            || libc::setsockopt(
                socket.as_raw_fd(),
                libc::IPPROTO_IP,
                libc::IP_BOUND_IF,
                (&index as *const u32).cast(),
                4,
            ) != 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
pub(super) fn usb(device: &str, sink: &mut impl Write, stop: &AtomicBool) -> io::Result<()> {
    let id = device
        .parse::<u64>()
        .ok()
        .filter(|v| *v != 0)
        .ok_or_else(|| invalid("Invalid USB device"))?;
    let mut it = 0;
    let matching = unsafe { IOServiceMatching(c"IOUSBHostInterface".as_ptr()) };
    if matching.is_null() || unsafe { IOServiceGetMatchingServices(0, matching, &mut it) } != 0 {
        return Err(invalid("IOKit enumeration failed"));
    }
    let mut result = Err(invalid("DJI USB disconnected"));
    loop {
        let service = unsafe { IOIteratorNext(it) };
        if service == 0 {
            break;
        }
        let mut current = 0;
        let found = unsafe { IORegistryEntryGetRegistryEntryID(service, &mut current) } == 0
            && current == id
            && property(service, c"idVendor") == Some(0x2ca3)
            && property(service, c"idProduct") == Some(0x20)
            && property(service, c"bInterfaceNumber") == Some(1);
        if found {
            result = rndis::receive(service, sink, stop);
        }
        unsafe {
            IOObjectRelease(service);
        }
        if found {
            break;
        }
    }
    unsafe {
        IOObjectRelease(it);
    }
    result
}
