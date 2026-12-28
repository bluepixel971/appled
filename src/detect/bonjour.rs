use std::collections::BTreeMap;

use mdns_sd::{Receiver, ResolvedService, ServiceDaemon, ServiceEvent, instance_name_unescaped};

use super::{Connection, Detected};

const MOBILE_SYNC: &str = "_apple-mobdev2._tcp.local.";
const AIRPLAY_AUDIO: &str = "_raop._tcp.local.";

/// Service types to look for, and whether only Apple devices announce them.
const SERVICES: [(&str, bool); 6] = [
    // iPhone and iPad with Wi-Fi sync
    (MOBILE_SYNC, true),
    ("_remotepairing._tcp.local.", true),
    // Mac, Apple TV, HomePod, iPhone, iPad
    ("_companion-link._tcp.local.", true),
    // AirPort base stations
    ("_airport._tcp.local.", true),
    // Also offered by TVs and speakers of other makers
    ("_airplay._tcp.local.", false),
    (AIRPLAY_AUDIO, false),
];

/// Start of every Apple model identifier seen on a network
const MODELS: [&str; 10] = [
    "iPhone",
    "iPad",
    "iPod",
    "AppleTV",
    "AudioAccessory",
    "Mac",
    "iMac",
    "AirPort",
    "RealityDevice",
    "HomeAccessory",
];

/// Listens for announcements in the background.
pub struct Browser {
    daemon: ServiceDaemon,
    searches: Vec<(Receiver<ServiceEvent>, bool)>,
    /// Current services by full name, and whether only Apple devices offer them
    services: BTreeMap<String, (Box<ResolvedService>, bool)>,
}

impl Browser {
    pub fn new() -> mdns_sd::Result<Self> {
        let daemon = ServiceDaemon::new()?;
        let searches = SERVICES
            .iter()
            .map(|&(service, apple_only)| Ok((daemon.browse(service)?, apple_only)))
            .collect::<mdns_sd::Result<_>>()?;
        Ok(Self {
            daemon,
            searches,
            services: BTreeMap::new(),
        })
    }

    pub fn devices(&mut self) -> Vec<Detected> {
        for (events, apple_only) in &self.searches {
            while let Ok(event) = events.try_recv() {
                match event {
                    ServiceEvent::ServiceResolved(service) => {
                        self.services
                            .insert(service.fullname.clone(), (service, *apple_only));
                    }
                    ServiceEvent::ServiceRemoved(_, fullname) => {
                        self.services.remove(&fullname);
                    }
                    _ => {}
                }
            }
        }

        // One device announces several services; its host name ties them together.
        let mut hosts: BTreeMap<String, Host> = BTreeMap::new();
        for (service, apple_only) in self.services.values() {
            hosts
                .entry(service.get_hostname().to_lowercase())
                .or_default()
                .add(service, *apple_only);
        }
        hosts.into_values().filter_map(Host::into_device).collect()
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        // The process works without it, so a failure to stop is of no consequence.
        let _ = self.daemon.shutdown();
    }
}

#[derive(Default)]
struct Host {
    apple: bool,
    host_name: String,
    name: Option<String>,
    model: Option<String>,
    os_version: Option<String>,
    addresses: Vec<String>,
}

impl Host {
    fn add(&mut self, service: &ResolvedService, apple_only: bool) {
        let property = |keys: &[&str]| {
            keys.iter()
                .find_map(|key| service.txt_properties.get_property_val_str(key))
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        };
        if let Some(model) = property(&["model", "rpMd", "am"]).filter(|m| is_apple_model(m)) {
            self.apple = true;
            self.model = Some(model);
        }
        self.apple |= apple_only;
        if self.os_version.is_none() {
            self.os_version = property(&["osvers", "ov"]);
        }

        self.host_name = service.get_hostname().to_owned();
        if self.name.is_none() {
            let instance = service
                .get_fullname()
                .strip_suffix(&format!(".{}", service.ty_domain))
                .map(instance_name_unescaped);
            self.name = instance.and_then(|name| readable_name(&service.ty_domain, &name));
        }
        for address in service.get_addresses() {
            let address = address.to_ip_addr().to_string();
            if !self.addresses.contains(&address) {
                self.addresses.push(address);
            }
        }
    }

    fn into_device(mut self) -> Option<Detected> {
        if !self.apple {
            return None;
        }
        // IPv4 first: it is what people recognise.
        self.addresses
            .sort_by_key(|address| (address.contains(':'), address.clone()));
        let host = self.host_name.trim_end_matches('.');
        let host = host.strip_suffix(".local").unwrap_or(host);
        let mut device = Detected::new(Connection::Wifi);
        device.name = self.name.or_else(|| Some(host.to_owned()));
        device.identifier = self.model;
        device.os_version = self.os_version;
        device.addresses = self.addresses;
        Some(device)
    }
}

/// The device name in a service instance name, if there is one.
fn readable_name(service_type: &str, instance: &str) -> Option<String> {
    match service_type {
        // `<MAC>@<address>` and a random identifier
        MOBILE_SYNC | "_remotepairing._tcp.local." => None,
        // `<MAC>@<name>`
        AIRPLAY_AUDIO => Some(instance.split_once('@')?.1.to_owned()),
        _ => Some(instance.to_owned()),
    }
}

fn is_apple_model(model: &str) -> bool {
    MODELS.iter().any(|prefix| model.starts_with(prefix)) && model.contains(',')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_apple_models_from_other_airplay_devices() {
        assert!(is_apple_model("AppleTV11,1") && is_apple_model("MacBookPro18,3"));
        assert!(!is_apple_model("OLED55C1") && !is_apple_model("Macrosystem TV"));
    }

    #[test]
    fn extracts_names() {
        let name = readable_name(AIRPLAY_AUDIO, "A1B2C3D4E5F6@Living Room");
        assert_eq!(name.as_deref(), Some("Living Room"));
        assert_eq!(readable_name(MOBILE_SYNC, "a1:b2@fe80::1"), None);
    }
}
