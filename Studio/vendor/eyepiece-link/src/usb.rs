//! The goggles' link interfaces in the tinkerglass USB mode: two identical interfaces (vendor
//! class ff, subclass 54, protocol 1; one bulk OUT and one bulk IN endpoint each), each a
//! connection of tinkerglass' control link (see [`crate::control`]). A program claims one; the
//! tinkerglass web app takes only the first, so pcdisplay takes the highest free one (as
//! `tg screencast` does). Other interfaces stay untouched (adb keeps its own).

use nusb::descriptors::{ConfigurationDescriptor, TransferType};
use nusb::transfer::Direction;
use nusb::{Device, DeviceInfo, Interface, MaybeFuture};

const DJI_VENDOR_ID: u16 = 0x2ca3;
const GOGGLES_PRODUCT_ID: u16 = 0x0020;
/// The interfaces are found by class / subclass / protocol, never by their number or name
/// (tinkerglass `contract/device.json` `usb.link_protocol`).
const TG_CLASS: u8 = 0xff;
const TG_SUBCLASS: u8 = 0x54;
const LINK_PROTOCOL: u8 = 0x01;

fn is_link(class: u8, subclass: u8, protocol: u8) -> bool {
    (class, subclass, protocol) == (TG_CLASS, TG_SUBCLASS, LINK_PROTOCOL)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BulkEndpoints {
    pub interface_number: u8,
    pub in_address: u8,
    pub out_address: u8,
}

pub struct UsbDevice {
    pub device: Device,
    pub interface: Interface,
    pub endpoints: BulkEndpoints,
    /// the goggles' USB serial number, if they report one
    pub serial: Option<String>,
}

struct Candidate {
    device: DeviceInfo,
    /// its link interfaces
    interfaces: Vec<u8>,
}

fn device_serial(device: &DeviceInfo) -> Result<Option<String>, String> {
    match device.serial_number() {
        Some(serial) => Ok(Some(serial.to_owned())),
        None => device
            .get_serial_number_string()
            .wait()
            .map_err(|e| format!("cannot read Goggles USB serial number ({e})")),
    }
}

fn serial_matches(device: &DeviceInfo, wanted: Option<&str>) -> Result<bool, String> {
    let Some(wanted) = wanted else {
        return Ok(true);
    };
    Ok(device_serial(device)?.as_deref() == Some(wanted))
}

/// The one message for "not there": no goggles, or goggles in another USB mode.
pub const NOT_IN_MODE: &str = "goggles found, but not in tinkerglass USB mode: start the tinkerglass mods \
     at power-on (boot start, set in the tinkerglass web app), then connect again";

fn find_candidate(serial: Option<&str>) -> Result<Candidate, String> {
    let devices = nusb::list_devices()
        .wait()
        .map_err(|e| format!("cannot enumerate USB devices ({e})"))?;
    let mut goggles_seen = 0;
    let mut candidates = Vec::new();

    for device in devices.filter(|device| {
        device.vendor_id() == DJI_VENDOR_ID && device.product_id() == GOGGLES_PRODUCT_ID
    }) {
        if !serial_matches(&device, serial)? {
            continue;
        }
        goggles_seen += 1;
        let interfaces: Vec<u8> = device
            .interfaces()
            .filter(|i| is_link(i.class(), i.subclass(), i.protocol()))
            .map(|i| i.interface_number())
            .collect();
        if !interfaces.is_empty() {
            candidates.push(Candidate { device: device.clone(), interfaces });
        }
    }

    match candidates.len() {
        0 if goggles_seen == 0 => {
            let selection = serial.map(|s| format!(" with USB serial {s}")).unwrap_or_default();
            Err(format!(
                "goggles not found in tinkerglass USB mode: no DJI Goggles 3{selection} on USB \
                 (connect them and switch them on)"
            ))
        }
        0 => Err(NOT_IN_MODE.into()),
        1 => Ok(candidates.pop().unwrap()),
        count => Err(format!("found {count} goggles in tinkerglass USB mode; specify --serial to select one")),
    }
}

/// Both link interfaces are held: who usually holds them.
pub const LINKS_BUSY: &str = "both link interfaces of the goggles are in use by other programs (another \
     pcdisplay, a second tinkerglass web app tab or window, a tg command such as tg screencast): close \
     one, or replug the goggles";

/// A claim that failed: held by another program, or another error.
#[derive(Debug)]
enum Claim {
    Busy,
    Failed(String),
}

/// Claim the first interface of `order` that is free; a held one is skipped, any other error stops.
fn claim_first<T>(order: &[u8], mut claim: impl FnMut(u8) -> Result<T, Claim>) -> Result<T, String> {
    for &n in order {
        match claim(n) {
            Ok(t) => return Ok(t),
            Err(Claim::Busy) => continue,
            Err(Claim::Failed(e)) => return Err(e),
        }
    }
    Err(LINKS_BUSY.into())
}

/// The order to try the link interfaces in: the highest first (the web app takes only the first).
fn link_order(mut interfaces: Vec<u8>) -> Vec<u8> {
    interfaces.sort_unstable_by(|a, b| b.cmp(a));
    interfaces.dedup();
    interfaces
}

/// Open the goggles and claim a free link interface (the highest first).
pub fn open_link(serial: Option<&str>) -> Result<UsbDevice, String> {
    let candidate = find_candidate(serial)?;
    let serial = device_serial(&candidate.device).ok().flatten();
    let device = candidate.device.open().wait().map_err(|e| {
        format!("cannot open the goggles' USB device (check driver and permissions: {e})")
    })?;
    let config = device.active_configuration().map_err(|e| {
        format!("the goggles' USB device has no active configuration ({e}); reconnect the USB cable")
    })?;
    let order = link_order(candidate.interfaces);
    let (interface, endpoints) = claim_first(&order, |n| {
        let endpoints = bulk_endpoints(&config, n).map_err(Claim::Failed)?;
        // Only this interface is opened; the others belong to other programs.
        let interface = device.claim_interface(n).wait().map_err(|e| {
            if claim_denied(&e) {
                Claim::Busy
            } else {
                Claim::Failed(format!("cannot claim the link interface {n} ({e})"))
            }
        })?;
        Ok((interface, endpoints))
    })?;
    Ok(UsbDevice { device, interface, endpoints, serial })
}

/// Claiming an interface another process holds: busy (Linux, macOS), access denied (Windows:
/// WinUSB refuses the second open with ERROR_ACCESS_DENIED, which nusb reports as an OS error).
fn claim_denied(error: &nusb::Error) -> bool {
    use nusb::ErrorKind;
    matches!(error.kind(), ErrorKind::Busy | ErrorKind::PermissionDenied) || (cfg!(windows) && error.os_error() == Some(5))
}

/// A USB transfer's error, said for people where the platform's is cryptic.
pub(crate) fn io_error(error: std::io::Error) -> std::io::Error {
    #[cfg(target_os = "macos")]
    if error.get_ref().and_then(|e| e.downcast_ref::<nusb::transfer::TransferError>())
        == Some(&nusb::transfer::TransferError::Unknown(0xe00002ed))
    {
        return std::io::Error::new(
            std::io::ErrorKind::ConnectionAborted,
            "USB device not responding (IOKit 0xe00002ed); check the USB cable and hub",
        );
    }
    error
}

fn bulk_endpoints(
    config: &ConfigurationDescriptor<'_>,
    interface_number: u8,
) -> Result<BulkEndpoints, String> {
    let name = "link interface";
    let mut descriptors = config.interface_alt_settings().filter(|descriptor| {
        descriptor.interface_number() == interface_number && descriptor.alternate_setting() == 0
    });
    let descriptor = descriptors.next().ok_or_else(|| {
        format!("{name} {interface_number} is missing alternate setting 0")
    })?;
    if descriptors.next().is_some() {
        return Err(format!("{name} {interface_number} has duplicate alternate setting 0"));
    }
    if !is_link(descriptor.class(), descriptor.subclass(), descriptor.protocol())
        || descriptor.num_endpoints() != 2
    {
        return Err(format!("{name} {interface_number} has unexpected class or endpoint count"));
    }

    // Endpoints are found by direction and type, never by address.
    let mut input = None;
    let mut output = None;
    for endpoint in descriptor.endpoints() {
        if endpoint.transfer_type() != TransferType::Bulk || endpoint.max_packet_size() == 0 {
            return Err(format!("{name} {interface_number} has an invalid endpoint descriptor"));
        }
        let value = endpoint.address();
        let slot = match endpoint.direction() {
            Direction::In => &mut input,
            Direction::Out => &mut output,
        };
        if slot.replace(value).is_some() {
            return Err(format!("{name} {interface_number} has duplicate endpoint directions"));
        }
    }
    let in_address = input
        .ok_or_else(|| format!("{name} {interface_number} has no bulk IN endpoint"))?;
    let out_address = output
        .ok_or_else(|| format!("{name} {interface_number} has no bulk OUT endpoint"))?;

    Ok(BulkEndpoints {
        interface_number,
        in_address,
        out_address,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Interface 9: ff/54/01, OUT 0x01 then IN 0x82, 512-byte packets (high speed).
    fn config() -> ConfigurationDescriptor<'static> {
        const BYTES: &[u8] = &[
            9, 2, 32, 0, 1, 1, 0, 0x80, 50, 9, 4, 9, 0, 2, 0xff, 0x54, 0x01, 1, 7, 5, 0x01, 2, 0,
            2, 0, 7, 5, 0x82, 2, 0, 2, 0,
        ];
        ConfigurationDescriptor::new(BYTES).unwrap()
    }

    /// Interfaces 9 and 10, both link interfaces (the tinkerglass USB mode's).
    fn two_links() -> Vec<u8> {
        let mut bytes = config().as_bytes().to_vec();
        let second = [9, 4, 10, 0, 2, 0xff, 0x54, 0x01, 2, 7, 5, 0x02, 2, 0, 2, 0, 7, 5, 0x83, 2, 0, 2, 0];
        bytes.extend_from_slice(&second);
        bytes[2] = bytes.len() as u8;
        bytes[4] = 2;
        bytes
    }

    #[test]
    fn matches_by_class_subclass_protocol() {
        assert!(is_link(0xff, 0x54, 0x01));
        // the 0.4.0 layout's control 1 (02) and video (03) interfaces are gone
        assert!(!is_link(0xff, 0x54, 0x02));
        assert!(!is_link(0xff, 0x54, 0x03));
        assert!(!is_link(0xff, 0x43, 0x01));
        assert!(!is_link(0x08, 0x54, 0x01));
    }

    #[test]
    fn discovers_bulk_pair_by_direction() {
        let endpoints = bulk_endpoints(&config(), 9).unwrap();
        assert_eq!(
            endpoints,
            BulkEndpoints {
                interface_number: 9,
                in_address: 0x82,
                out_address: 0x01,
            }
        );
    }

    #[test]
    fn both_link_interfaces_have_their_own_endpoints() {
        let bytes = two_links();
        let config = ConfigurationDescriptor::new(&bytes).unwrap();
        let a = bulk_endpoints(&config, 9).unwrap();
        let b = bulk_endpoints(&config, 10).unwrap();
        assert_eq!((a.out_address, a.in_address), (0x01, 0x82));
        assert_eq!((b.out_address, b.in_address), (0x02, 0x83));
        assert!(bulk_endpoints(&config, 8).is_err());
    }

    #[test]
    fn endpoint_order_and_addresses_do_not_matter() {
        let mut bytes = config().as_bytes().to_vec();
        // IN first at 0x85, OUT second at 0x04
        bytes[20] = 0x85;
        bytes[27] = 0x04;
        let config = ConfigurationDescriptor::new(&bytes).unwrap();
        let endpoints = bulk_endpoints(&config, 9).unwrap();
        assert_eq!((endpoints.in_address, endpoints.out_address), (0x85, 0x04));
    }

    #[test]
    fn rejects_other_interfaces() {
        for (at, value) in [(14, 2u8), (16, 2), (16, 3)] {
            let mut bytes = config().as_bytes().to_vec();
            bytes[at] = value;
            let config = ConfigurationDescriptor::new(&bytes).unwrap();
            assert!(bulk_endpoints(&config, 9).is_err(), "byte {at} = {value}");
        }
    }

    #[test]
    fn rejects_non_bulk_endpoint() {
        let mut bytes = config().as_bytes().to_vec();
        bytes[21] = 3;
        let config = ConfigurationDescriptor::new(&bytes).unwrap();
        assert!(bulk_endpoints(&config, 9).is_err());
    }

    #[test]
    fn the_highest_free_link_interface_is_claimed() {
        assert_eq!(link_order(vec![9, 10]), [10, 9]);
        // 10 held (by another pcdisplay or a tg command): 9
        let mut tried = Vec::new();
        let got = claim_first(&[10, 9], |n| {
            tried.push(n);
            if n == 10 { Err(Claim::Busy) } else { Ok(n) }
        });
        assert_eq!((got, tried), (Ok(9), vec![10, 9]));
        // both held: who usually holds them
        let e = claim_first::<u8>(&[10, 9], |_| Err(Claim::Busy)).unwrap_err();
        assert!(e.contains("both link interfaces"), "{e}");
        // another error stops at once
        let e = claim_first::<u8>(&[10, 9], |n| {
            assert_eq!(n, 10);
            Err(Claim::Failed("no access".into()))
        });
        assert_eq!(e.unwrap_err(), "no access");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn usb_not_responding_is_fatal_but_read_poll_timeouts_are_not() {
        use nusb::transfer::TransferError;

        let error = io_error(TransferError::Unknown(0xe00002ed).into());
        assert_eq!(error.kind(), std::io::ErrorKind::ConnectionAborted);
        assert!(error.to_string().contains("USB device not responding"));
        assert!(error.to_string().contains("USB cable"));

        for error in [
            std::io::Error::from(std::io::ErrorKind::TimedOut),
            TransferError::Cancelled.into(),
            TransferError::Unknown(0x1234).into(),
        ] {
            let kind = error.kind();
            let message = error.to_string();
            let mapped = io_error(error);
            assert_eq!(mapped.kind(), kind);
            assert_eq!(mapped.to_string(), message);
        }
    }
}
