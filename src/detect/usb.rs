use nusb::MaybeFuture;

use super::{Chip, Connection, Detected, Mode};

const APPLE: u16 = 0x05ac;
const HUB_CLASS: u8 = 9;

pub struct UsbDevice {
    pub device: Detected,
    /// Whether usbmuxd could tell more about it
    pub has_details: bool,
}

pub fn devices() -> Result<Vec<UsbDevice>, nusb::Error> {
    Ok(nusb::list_devices()
        .wait()?
        .filter(|info| info.vendor_id() == APPLE && info.class() != HUB_CLASS)
        .map(|info| {
            describe(
                info.product_id(),
                info.device_version(),
                info.product_string(),
                info.serial_number(),
            )
        })
        .collect())
}

fn describe(
    product_id: u16,
    version: u16,
    product: Option<&str>,
    serial: Option<&str>,
) -> UsbDevice {
    let mut device = Detected::new(Connection::Usb);
    device.mode = match product_id {
        0x1222 | 0x1227 => Mode::Dfu,
        0x1280..=0x1283 => Mode::Recovery,
        _ => Mode::Normal,
    };
    device.name = product.and_then(clean).map(str::to_owned);
    let serial = serial.and_then(clean);
    if device.mode == Mode::Normal {
        device.serial = serial.map(str::to_owned);
    } else if let Some(serial) = serial {
        // Boot loaders put a list of fields here: `CPID:8110 ... BDID:0C ... SRNM:[X]`
        let field = |key: &str| {
            serial
                .split_whitespace()
                .find_map(|part| part.strip_prefix(key)?.strip_prefix(':'))
        };
        let hex = |key| u32::from_str_radix(field(key)?, 16).ok();
        device.chip = hex("CPID")
            .zip(hex("BDID"))
            .map(|(cpid, bdid)| Chip { cpid, bdid });
        device.serial = field("SRNM")
            .map(|serial| serial.trim_matches(['[', ']']).to_owned())
            .or_else(|| field("ECID").map(|ecid| format!("ECID {ecid}")));
    }
    // iPhone, iPad and iPod touch
    let has_details = (0x1290..=0x12af).contains(&product_id);
    if has_details {
        device.identifier = device
            .name
            .as_deref()
            .and_then(|family| identifier(family, version));
    }
    UsbDevice {
        device,
        has_details,
    }
}

/// Newer iPhones pad their serial number with zero bytes.
fn clean(text: &str) -> Option<&str> {
    let text = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!text.is_empty()).then_some(text)
}

/// Newer devices give their model as USB device version: an iPhone with version
/// 17.01 is an `iPhone17,1`. Old ones leave the major version at zero.
fn identifier(family: &str, version: u16) -> Option<String> {
    // Binary-coded decimal: each hexadecimal digit is a decimal one.
    let major: u8 = format!("{:x}", version >> 8).parse().ok()?;
    let minor: u8 = format!("{:x}", version & 0xff).parse().ok()?;
    (major > 0 && minor > 0 && matches!(family, "iPhone" | "iPad" | "iPod"))
        .then(|| format!("{family}{major},{minor}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_chip_in_recovery_mode() {
        let serial =
            "CPID:8110 CPRV:11 CPFM:03 SCEP:01 BDID:0C ECID:001A2B3C IBFL:3D SRNM:[ABC123]";
        let device = describe(
            0x1281,
            0,
            Some("Apple Mobile Device (Recovery Mode)"),
            Some(serial),
        )
        .device;
        assert_eq!(device.mode, Mode::Recovery);
        assert_eq!(
            device.chip,
            Some(Chip {
                cpid: 0x8110,
                bdid: 12
            })
        );
        assert_eq!(device.serial.as_deref(), Some("ABC123"));
    }

    #[test]
    fn classic_ipod_is_a_plain_usb_device() {
        let found = describe(0x1261, 0x0100, Some("iPod"), Some("000A27001234"));
        assert_eq!(found.device.name.as_deref(), Some("iPod"));
        assert!(!found.has_details);
        assert!(describe(0x12a8, 0, None, None).has_details);
    }

    #[test]
    fn removes_padding_from_serial_numbers() {
        let device = describe(0x12a8, 0x1703, Some("iPhone"), Some("00008140ABC\0\0\0")).device;
        assert_eq!(device.serial.as_deref(), Some("00008140ABC"));
    }

    #[test]
    fn reads_the_model_from_the_device_version() {
        assert_eq!(identifier("iPhone", 0x1701).as_deref(), Some("iPhone17,1"));
        assert_eq!(identifier("iPad", 0x1311).as_deref(), Some("iPad13,11"));
        assert_eq!(identifier("iPhone", 0x0001), None);
        assert_eq!(identifier("Keyboard", 0x1701), None);
    }
}
