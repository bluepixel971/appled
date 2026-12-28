//! Client for usbmuxd, the service that talks to iPhones, iPads and iPods. It is
//! built into macOS, part of Apple's drivers on Windows and a package on Linux.

use std::{
    collections::HashMap,
    io::{self, Read, Write},
    net::{SocketAddr, TcpStream},
    thread,
    time::{Duration, Instant},
};

use plist::{Dictionary, Value};

use super::{Connection, Detected};

pub const INSTALL_HINT: &str = if cfg!(windows) {
    "get it with `appled install driver`"
} else if cfg!(target_os = "linux") {
    "install the \"usbmuxd\" package"
} else {
    "reconnect the device"
};

const TIMEOUT: Duration = Duration::from_secs(3);
/// Windows takes seconds to report that nothing listens on a local port.
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
/// How soon to ask a device again that gave no details
const RETRY: Duration = Duration::from_secs(3);
const LOCKDOWN_PORT: u16 = 62078;
const PLIST_MESSAGE: u32 = 8;
const MAX_MESSAGE: usize = 16 * 1024 * 1024;

trait Stream: Read + Write + Send {}
impl<T: Read + Write + Send> Stream for T {}

/// Lists devices, asking each one for its details only until it has answered.
#[derive(Default)]
pub struct Monitor {
    known: HashMap<u64, Known>,
}

struct Known {
    device: Detected,
    asked: Instant,
}

impl Monitor {
    pub fn devices(&mut self) -> io::Result<Vec<Detected>> {
        let mut stream = connect()?;
        let reply = request(&mut *stream, message("ListDevices"))?;
        let listed: Vec<(u64, Detected)> = reply
            .get("DeviceList")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("no device list"))?
            .iter()
            .filter_map(|entry| parse(entry.as_dictionary()?))
            .collect();

        // The service gives a new ID to a device that is plugged in again.
        self.known
            .retain(|id, _| listed.iter().any(|(listed, _)| listed == id));
        let ask: Vec<(u64, Detected)> = listed
            .iter()
            .filter(|(id, _)| {
                self.known.get(id).is_none_or(|known| {
                    known.device.identifier.is_none() && known.asked.elapsed() > RETRY
                })
            })
            .cloned()
            .collect();
        let answers: Vec<_> = thread::scope(|scope| {
            let threads: Vec<_> = ask
                .into_iter()
                .map(|(id, device)| scope.spawn(move || (id, add_details(id, device))))
                .collect();
            threads
                .into_iter()
                .map(|thread| thread.join().expect("a device thread panicked"))
                .collect()
        });
        for (id, device) in answers {
            let asked = Instant::now();
            self.known.insert(id, Known { device, asked });
        }
        Ok(listed
            .iter()
            .filter_map(|(id, _)| Some(self.known.get(id)?.device.clone()))
            .collect())
    }
}

fn parse(entry: &Dictionary) -> Option<(u64, Detected)> {
    let properties = entry.get("Properties")?.as_dictionary()?;
    let mut device = Detected::new(match string(properties, "ConnectionType").as_deref() {
        Some("Network") => Connection::Wifi,
        _ => Connection::Usb,
    });
    device.serial = string(properties, "SerialNumber");
    Some((entry.get("DeviceID")?.as_unsigned_integer()?, device))
}

fn add_details(id: u64, mut device: Detected) -> Detected {
    // Still worth listing if it does not answer, e.g. because it is asleep.
    if let Ok(values) = lockdown_values(id) {
        device.name = string(&values, "DeviceName");
        device.identifier = string(&values, "ProductType");
        device.os_version = string(&values, "ProductVersion");
        device.build = string(&values, "BuildVersion");
    }
    device
}

/// Asks the device for the values it gives out without being paired.
fn lockdown_values(device_id: u64) -> io::Result<Dictionary> {
    let mut stream = connect()?;
    let mut connect = message("Connect");
    connect.insert("DeviceID".into(), device_id.into());
    // The service expects the port in network byte order.
    connect.insert("PortNumber".into(), u64::from(LOCKDOWN_PORT.to_be()).into());
    let reply = request(&mut *stream, connect)?;
    if reply.get("Number").and_then(Value::as_unsigned_integer) != Some(0) {
        return Err(io::Error::other("the device refused the connection"));
    }

    // From here on the stream leads to the device, which frames messages differently.
    let mut query = Dictionary::new();
    query.insert("Label".into(), "appled".into());
    query.insert("Request".into(), "GetValue".into());
    let body = to_xml(query)?;
    let length = u32::try_from(body.len()).map_err(io::Error::other)?;
    stream.write_all(&length.to_be_bytes())?;
    stream.write_all(&body)?;
    let mut length = [0; 4];
    stream.read_exact(&mut length)?;
    let mut reply = read_plist(&mut *stream, u32::from_be_bytes(length) as usize)?;
    reply
        .remove("Value")
        .and_then(Value::into_dictionary)
        .ok_or_else(|| invalid("the device sent no values"))
}

/// Connects to `USBMUXD_SOCKET_ADDRESS` if set (`UNIX:/path` or `host:port`, as in
/// libimobiledevice), otherwise to the platform's default.
fn connect() -> io::Result<Box<dyn Stream>> {
    match std::env::var("USBMUXD_SOCKET_ADDRESS") {
        Ok(address) if !address.is_empty() => match address.strip_prefix("UNIX:") {
            Some(path) => connect_unix(path),
            None => connect_tcp(address.parse().map_err(io::Error::other)?),
        },
        _ if cfg!(windows) => connect_tcp(SocketAddr::from(([127, 0, 0, 1], 27015))),
        _ => connect_unix("/var/run/usbmuxd"),
    }
}

fn connect_tcp(address: SocketAddr) -> io::Result<Box<dyn Stream>> {
    let stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(Box::new(stream))
}

#[cfg(unix)]
fn connect_unix(path: &str) -> io::Result<Box<dyn Stream>> {
    let stream = std::os::unix::net::UnixStream::connect(path)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(Box::new(stream))
}

#[cfg(not(unix))]
fn connect_unix(_path: &str) -> io::Result<Box<dyn Stream>> {
    Err(io::ErrorKind::Unsupported.into())
}

fn message(kind: &str) -> Dictionary {
    let mut message = Dictionary::new();
    message.insert("MessageType".into(), kind.into());
    message.insert("ProgName".into(), "appled".into());
    message.insert("ClientVersionString".into(), "appled".into());
    message
}

/// Sends one usbmuxd message: four little-endian words (total length, version,
/// type, tag) followed by a property list.
fn request(stream: &mut dyn Stream, message: Dictionary) -> io::Result<Dictionary> {
    let body = to_xml(message)?;
    let length = u32::try_from(16 + body.len()).map_err(io::Error::other)?;
    for word in [length, 1, PLIST_MESSAGE, 1] {
        stream.write_all(&word.to_le_bytes())?;
    }
    stream.write_all(&body)?;

    let mut header = [0; 16];
    stream.read_exact(&mut header)?;
    let length = u32::from_le_bytes([header[0], header[1], header[2], header[3]]) as usize;
    let length = length
        .checked_sub(16)
        .ok_or_else(|| invalid("reply too short"))?;
    read_plist(stream, length)
}

fn read_plist(stream: &mut dyn Stream, length: usize) -> io::Result<Dictionary> {
    if length > MAX_MESSAGE {
        return Err(invalid("reply too long"));
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body)?;
    Value::from_reader(io::Cursor::new(body))
        .map_err(io::Error::other)?
        .into_dictionary()
        .ok_or_else(|| invalid("reply is not a dictionary"))
}

fn to_xml(message: Dictionary) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    Value::Dictionary(message)
        .to_writer_xml(&mut body)
        .map_err(io::Error::other)?;
    Ok(body)
}

fn string(dictionary: &Dictionary, key: &str) -> Option<String> {
    Some(dictionary.get(key)?.as_string()?.to_owned())
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
