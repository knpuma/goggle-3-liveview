use super::*;
use std::ffi::CStr;
use std::os::windows::io::AsRawSocket;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp},
    Networking::WinSock::*,
    System::{Registry::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
};
use windows_sys::core::w;

struct Adapter {
    id: String,
    index: u32,
    dji: bool,
    online: bool,
    addresses: Vec<(Ipv4Addr, u8, bool)>,
}
fn guid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn dji_device(id: &str) -> bool {
    let key = wide(&format!(
        r"SYSTEM\CurrentControlSet\Control\Network\{{4D36E972-E325-11CE-BFC1-08002BE10318}}\{{{id}}}\Connection"
    ));
    let mut buf = [0u16; 512];
    let mut size = size_of_val(&buf) as u32;
    unsafe {
        if RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            w!("PnpInstanceID"),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        ) != 0
        {
            return false;
        }
    }
    let pnp = String::from_utf16_lossy(&buf).to_ascii_uppercase();
    pnp.strip_prefix(r"USB\VID_2CA3&PID_0020")
        .is_some_and(|tail| tail.starts_with(['&', '\\']))
}
fn inventory() -> Vec<Adapter> {
    let mut entries = Vec::new();
    let mut size = 16384;
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    for _ in 0..3 {
        if size > 16 * 1024 * 1024 {
            break;
        }
        // All pointers returned by GetAdaptersAddresses are valid only while
        // this aligned backing store lives. Copy out address data immediately.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let mut current = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        unsafe {
            match GetAdaptersAddresses(AF_INET as u32, flags, null_mut(), current, &mut size) {
                ERROR_BUFFER_OVERFLOW => continue,
                0 => {}
                _ => break,
            }
            while let Some(a) = current.as_ref() {
                current = a.Next;
                let index = a.Anonymous1.Anonymous.IfIndex;
                if index == 0 || a.AdapterName.is_null() {
                    continue;
                }
                let name = CStr::from_ptr(a.AdapterName.cast()).to_string_lossy();
                let id = name.trim_matches(['{', '}']).to_ascii_lowercase();
                if !guid(&id) {
                    continue;
                }
                let mut addresses = Vec::new();
                let mut next = a.FirstUnicastAddress;
                while let Some(ip) = next.as_ref() {
                    next = ip.Next;
                    if ip.Address.lpSockaddr.is_null()
                        || ip.Address.iSockaddrLength < size_of::<SOCKADDR_IN>() as i32
                    {
                        continue;
                    }
                    let addr = &*ip.Address.lpSockaddr.cast::<SOCKADDR_IN>();
                    if addr.sin_family != AF_INET {
                        continue;
                    }
                    let ip4 = Ipv4Addr::from(addr.sin_addr.S_un.S_addr.to_ne_bytes());
                    addresses.push((
                        ip4,
                        ip.OnLinkPrefixLength,
                        ip.DadState == IpDadStatePreferred,
                    ));
                }
                let dji = dji_device(&id);
                let online = matches!(a.IfType, IF_TYPE_IEEE80211 | IF_TYPE_ETHERNET_CSMACD)
                    && a.OperStatus == IfOperStatusUp;
                entries.push(Adapter {
                    id,
                    index,
                    addresses,
                    online,
                    dji,
                });
            }
        }
        break;
    }
    entries.sort_by_key(|a| a.index);
    entries
}
pub(super) fn devices() -> Vec<(String, String)> {
    inventory()
        .into_iter()
        .filter(|a| a.dji)
        .map(|a| (format!("dji:{}", a.id), format!("DJI USB · {}", a.index)))
        .collect()
}
fn wifi() -> Vec<(String, u32, Ipv4Addr)> {
    inventory()
        .into_iter()
        .filter(|a| !a.dji && a.online)
        .filter_map(|a| {
            let ip = a
                .addresses
                .iter()
                .find(|(ip, _, ready)| *ready && ip.is_private())?
                .0;
            Some((a.id, a.index, ip))
        })
        .collect()
}
pub(super) fn adapters() -> Vec<(String, String)> {
    wifi()
        .into_iter()
        .map(|(id, index, ip)| (id, format!("{index} · {ip}")))
        .collect()
}
fn option(socket: &Socket, key: i32, val: u32) -> io::Result<()> {
    unsafe {
        if setsockopt(
            socket.as_raw_socket() as usize,
            IPPROTO_IP,
            key,
            (&val as *const u32).cast(),
            4,
        ) != 0
        {
            return Err(io::Error::from_raw_os_error(WSAGetLastError()));
        }
    }
    Ok(())
}
pub(super) fn pin(socket: &Socket, id: &str) -> io::Result<()> {
    let (_, index, local) = wifi()
        .into_iter()
        .find(|a| a.0 == id)
        .ok_or_else(|| invalid("Wi-Fi adapter unavailable"))?;
    option(socket, IP_UNICAST_IF, index.to_be())?;
    socket.bind(&SocketAddrV4::new(local, 0).into())
}
fn assigned(id: &str) -> io::Result<Option<(u32, Ipv4Addr)>> {
    let list = inventory();
    let dev = list
        .iter()
        .find(|a| a.id == id && a.dji)
        .ok_or_else(|| invalid("DJI USB adapter unavailable"))?;
    let addr = dev.addresses.iter().find(|(ip, prefix, ready)| {
        *prefix == 24
            && *ready
            && matches!(ip.octets(), [192, 168, 60, 1 | 3 | 4 | 5])
            && list
                .iter()
                .flat_map(|a| &a.addresses)
                .filter(|a| a.0 == *ip)
                .count()
                == 1
    });
    Ok(addr.map(|a| (dev.index, a.0)))
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemDirectoryW(buf: *mut u16, len: u32) -> u32;
}
fn prepare(id: &str, stop: &AtomicBool) -> io::Result<()> {
    if !guid(id) {
        return Err(invalid("Invalid adapter"));
    }
    // UAC only for the selected, present DJI adapter. Pass the built-in
    // setup script in memory so no elevated process loads a mutable script.
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let setup = include_str!("../../../Windows/scripts/Prepare-MultiUsb.ps1")
        .trim_start_matches('\u{feff}');
    let command = format!("& {{\n{setup}\n}} -AdapterId '{id}'");
    let payload: Vec<u8> = command.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let args = wide(&format!(
        "-NoProfile -NonInteractive -EncodedCommand {}",
        STANDARD.encode(payload)
    ));
    unsafe {
        let mut dir = [0u16; 512];
        let count = GetSystemDirectoryW(dir.as_mut_ptr(), 512) as usize;
        if count == 0 || count >= dir.len() {
            return Err(io::Error::last_os_error());
        }
        let exe = wide(&format!(
            r"{}\WindowsPowerShell\v1.0\powershell.exe",
            String::from_utf16_lossy(&dir[..count])
        ));
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = w!("runas");
        info.lpFile = exe.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err(io::Error::last_os_error());
        }
        let mut exit = 1;
        loop {
            let state = WaitForSingleObject(info.hProcess, 200);
            if state == WAIT_OBJECT_0 {
                GetExitCodeProcess(info.hProcess, &mut exit);
                break;
            }
            if state != WAIT_TIMEOUT || stop.load(Ordering::Acquire) {
                break;
            }
        }
        CloseHandle(info.hProcess);
        if exit != 0 {
            return Err(invalid("DJI USB setup did not complete"));
        }
    }
    Ok(())
}
pub(super) fn usb(id: &str, sink: &mut impl Write, stop: &AtomicBool) -> io::Result<()> {
    let mut adapter = assigned(id)?;
    if adapter.is_none() {
        if stop.load(Ordering::Acquire) {
            return Ok(());
        }
        prepare(id, stop)?;
        for _ in 0..24 {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            adapter = assigned(id)?;
            if adapter.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    let (index, ip) = adapter.ok_or_else(|| invalid("DJI USB address unavailable"))?;
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, None)?;
    socket.set_recv_buffer_size(2 * 1024 * 1024)?;
    // Outbound index in network order, inbound index in host order.
    option(&socket, IP_UNICAST_IF, index.to_be())?;
    option(&socket, IP_IFLIST, 1)?;
    option(&socket, IP_ADD_IFLIST, index)?;
    socket.bind(&SocketAddrV4::new(ip, 12346).into())?;
    socket.connect(&SocketAddrV4::new(Ipv4Addr::new(192, 168, 60, 2), 9003).into())?;
    dji::receive(socket.into(), sink, stop)
}
