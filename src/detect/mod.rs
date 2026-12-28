//! Finds Apple devices connected over USB or reachable on the local network.
//!
//! Three sources are combined, because none sees everything:
//! - raw USB: every Apple device, even without drivers or in recovery mode
//! - usbmuxd, Apple's device service: name, model and OS version of iPhones,
//!   iPads and iPods, over USB and Wi-Fi sync
//! - Bonjour: anything announcing itself on the network, such as Apple TV,
//!   HomePod, Mac, AirPort

mod bonjour;
#[cfg(windows)]
mod portable;
mod usb;
mod usbmux;
#[cfg(target_os = "linux")]
pub mod wsl;

#[cfg(windows)]
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Connection {
    Usb,
    Wifi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Normal,
    /// Waiting for a restore, showing the cable screen
    Recovery,
    /// Lowest-level restore mode, black screen
    Dfu,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Detected {
    pub connection: Connection,
    pub mode: Mode,
    pub name: Option<String>,
    /// E.g. `iPhone14,2`
    pub identifier: Option<String>,
    pub os_version: Option<String>,
    pub build: Option<String>,
    /// UDID or USB serial number
    pub serial: Option<String>,
    /// Chip and board, known in recovery and DFU mode. Together they identify the model.
    pub chip: Option<Chip>,
    pub addresses: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chip {
    pub cpid: u32,
    pub bdid: u32,
}

impl Detected {
    fn new(connection: Connection) -> Self {
        Self {
            connection,
            mode: Mode::Normal,
            name: None,
            identifier: None,
            os_version: None,
            build: None,
            serial: None,
            chip: None,
            addresses: Vec::new(),
        }
    }

    /// Stays the same while the device is connected, even as details become known.
    pub fn key(&self) -> (Connection, String) {
        let id = serial_key(&self.serial)
            .or_else(|| self.name.clone())
            .unwrap_or_default();
        (self.connection, id)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scan {
    pub devices: Vec<Detected>,
    /// Sources that could not be used; the others still contributed.
    pub warnings: Vec<String>,
}

/// Keeps looking for devices. Network devices announce themselves over time, so
/// the first [`poll`](Self::poll)s may not report all of them yet.
pub struct Scanner {
    /// Set in WSL, where it replaces everything else
    #[cfg(target_os = "linux")]
    bridge: Option<Result<wsl::Bridge, String>>,
    #[cfg(windows)]
    versions: Versions,
    mux: usbmux::Monitor,
    network: Result<bonjour::Browser, String>,
}

impl Default for Scanner {
    fn default() -> Self {
        Self::new()
    }
}

impl Scanner {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            bridge: wsl::is_wsl().then(wsl::Bridge::start),
            #[cfg(windows)]
            versions: Versions::default(),
            mux: usbmux::Monitor::default(),
            network: bonjour::Browser::new().map_err(|err| err.to_string()),
        }
    }

    /// Whether it has begun to look, which takes a moment in WSL.
    pub fn started(&self) -> bool {
        #[cfg(target_os = "linux")]
        if let Some(Ok(bridge)) = &self.bridge {
            return bridge.latest().is_some();
        }
        true
    }

    /// The devices present right now.
    pub fn poll(&mut self) -> Scan {
        #[cfg(target_os = "linux")]
        match &self.bridge {
            Some(Ok(bridge)) => return bridge.latest().unwrap_or_default(),
            Some(Err(problem)) => {
                return Scan {
                    devices: Vec::new(),
                    warnings: vec![problem.clone()],
                };
            }
            None => {}
        }
        let mut scan = Scan::default();
        #[cfg_attr(not(windows), expect(unused_mut))]
        let mut usb = usb::devices().unwrap_or_else(|err| {
            scan.warnings
                .push(format!("could not list USB devices: {err}"));
            Vec::new()
        });
        let mux = self.mux.devices().unwrap_or_else(|err| {
            #[cfg(windows)]
            self.versions.fill_in(&mut usb);
            #[cfg(windows)]
            let waiting = self.versions.waiting();
            #[cfg(not(windows))]
            let waiting = false;
            // Only worth mentioning when something is missing that it could tell.
            if !waiting
                && usb
                    .iter()
                    .any(|usb| usb.has_details && usb.device.os_version.is_none())
            {
                scan.warnings.push(format!(
                    "some details are missing because Apple's device service is not \
                     available ({err}); {}",
                    usbmux::INSTALL_HINT
                ));
            }
            Vec::new()
        });
        let network = match &mut self.network {
            Ok(browser) => browser.devices(),
            Err(err) => {
                scan.warnings
                    .push(format!("could not search the network: {err}"));
                Vec::new()
            }
        };
        scan.devices = merge(usb.into_iter().map(|d| d.device).collect(), mux, network);
        scan
    }
}

/// Remembers OS versions, and asks for them in the background: the Windows driver
/// can take many seconds to answer.
#[cfg(windows)]
#[derive(Default)]
struct Versions {
    known: HashMap<String, String>,
    answer: Option<Receiver<Vec<(String, String)>>>,
    asked: Option<Instant>,
}

#[cfg(windows)]
impl Versions {
    fn fill_in(&mut self, devices: &mut [usb::UsbDevice]) {
        const RETRY: Duration = Duration::from_secs(3);

        let present: Vec<String> = devices
            .iter()
            .filter(|usb| usb.has_details)
            .filter_map(|usb| serial_key(&usb.device.serial))
            .collect();
        // Forget unplugged devices: they may come back with another version.
        self.known.retain(|serial, _| present.contains(serial));
        match self.answer.as_ref().map(Receiver::try_recv) {
            Some(Ok(versions)) => {
                self.known.extend(
                    versions.into_iter().filter_map(|(serial, version)| {
                        Some((serial_key(&Some(serial))?, version))
                    }),
                );
                self.answer = None;
            }
            Some(Err(TryRecvError::Disconnected)) => self.answer = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
        let missing = present
            .iter()
            .any(|serial| !self.known.contains_key(serial));
        if missing
            && self.answer.is_none()
            && self.asked.is_none_or(|asked| asked.elapsed() > RETRY)
        {
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || sender.send(portable::os_versions()));
            self.answer = Some(receiver);
            self.asked = Some(Instant::now());
        }
        for usb in devices {
            usb.device.os_version = serial_key(&usb.device.serial)
                .and_then(|serial| self.known.get(&serial))
                .cloned();
        }
    }

    /// Whether an answer may still come soon
    fn waiting(&self) -> bool {
        const PATIENCE: Duration = Duration::from_secs(2);
        self.asked.is_some_and(|asked| asked.elapsed() < PATIENCE)
    }
}

/// Drops the less detailed entry where two sources saw the same device.
fn merge(usb: Vec<Detected>, mux: Vec<Detected>, network: Vec<Detected>) -> Vec<Detected> {
    let mut devices = mux;
    for device in usb {
        let known = devices.iter().any(|other| {
            other.connection == Connection::Usb
                && device.serial.is_some()
                && serial_key(&device.serial) == serial_key(&other.serial)
        });
        if !known {
            devices.push(device);
        }
    }
    for device in network {
        let existing = devices.iter_mut().find(|other| {
            other.connection == Connection::Wifi
                && device.name.is_some()
                && device.name == other.name
        });
        match existing {
            Some(other) => {
                for address in device.addresses {
                    if !other.addresses.contains(&address) {
                        other.addresses.push(address);
                    }
                }
            }
            None => devices.push(device),
        }
    }
    devices
}

/// usbmuxd writes newer UDIDs with a dash that the USB serial number lacks.
fn serial_key(serial: &Option<String>) -> Option<String> {
    serial
        .as_ref()
        .map(|serial| serial.replace('-', "").to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_device_seen_twice_is_listed_once_with_details() {
        let mut raw = Detected::new(Connection::Usb);
        raw.serial = Some("00008110001A2B3C4D5E6F70".into());
        let mut detailed = Detected::new(Connection::Usb);
        detailed.serial = Some("00008110-001A2B3C4D5E6F70".into());
        detailed.name = Some("Phone".into());
        let mut wifi = detailed.clone();
        wifi.connection = Connection::Wifi;

        let merged = merge(vec![raw], vec![detailed.clone(), wifi.clone()], vec![]);
        assert_eq!(merged, [detailed, wifi]);
    }

    #[test]
    fn devices_without_a_serial_are_all_kept() {
        let raw = Detected::new(Connection::Usb);
        assert_eq!(merge(vec![raw.clone(), raw], vec![], vec![]).len(), 2);
    }
}
