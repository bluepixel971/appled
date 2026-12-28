use serde::{Deserialize, Deserializer, Serialize};

use crate::family::Os;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub name: String,
    /// Apple's internal identifier, e.g. `iPhone14,2`
    pub identifier: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub boards: Vec<Board>,
}

/// A hardware variant, identified by the pair of chip and board ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub boardconfig: String,
    pub cpid: u32,
    pub bdid: u32,
}

/// A device together with its firmwares of one [`FirmwareKind`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceFirmwares {
    pub name: String,
    pub identifier: String,
    /// Empty when the API has none of the requested kind (it sends `null`).
    #[serde(default, deserialize_with = "null_as_default")]
    pub firmwares: Vec<Firmware>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FirmwareKind {
    /// Full restore image
    Ipsw,
    /// Over-the-air update
    Ota,
}

impl FirmwareKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FirmwareKind::Ipsw => "ipsw",
            FirmwareKind::Ota => "ota",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Firmware {
    pub identifier: String,
    /// As sent by the API; see [`Firmware::display_version`].
    pub version: String,
    pub buildid: String,
    pub url: String,
    pub filesize: u64,
    /// Whether Apple still signs it, i.e. whether it can still be installed
    pub signed: bool,
    pub releasedate: Option<String>,
    pub uploaddate: Option<String>,

    // IPSW only
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha1sum: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub md5sum: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256sum: Option<String>,

    // OTA only
    /// Build this update must be installed from; empty for a full update
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prerequisitebuildid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prerequisiteversion: Option<String>,
    /// E.g. `Beta`; empty for most updates
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub releasetype: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marketingversion: Option<String>,
}

impl Firmware {
    /// The version people know. Apple prefixes OTA versions with a dummy `9.9.`
    /// (`9.9.27.3.1` is 27.3.1).
    pub fn display_version(&self) -> &str {
        self.version.strip_prefix("9.9.").unwrap_or(&self.version)
    }
}

/// Everything released on one day.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseDay {
    pub date: String,
    #[serde(default, deserialize_with = "null_as_default")]
    pub releases: Vec<Release>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    /// E.g. `iOS 27.3.1 (24C101)`
    pub name: String,
    pub date: String,
    /// Number of firmware files in the release
    pub count: u32,
    /// E.g. `iOS`, `iOS OTA`, `macOS`
    #[serde(rename = "type")]
    pub kind: String,
    /// What it is really for, since `kind` says `iOS OTA` for several systems.
    /// Empty for software such as iTunes.
    #[serde(skip_deserializing)]
    pub systems: Vec<Os>,
}

impl Release {
    /// The build number in the name
    pub fn build(&self) -> Option<&str> {
        self.name.rsplit_once('(')?.1.strip_suffix(')')
    }

    /// The name with the right systems and without the dummy version prefix.
    pub fn label(&self) -> String {
        let name = self.name.replacen(" 9.9.", " ", 1);
        match name.strip_prefix("iOS OTA ") {
            Some(rest) if !self.systems.is_empty() => {
                let systems: Vec<String> = self.systems.iter().map(Os::to_string).collect();
                format!("{} {rest} OTA", systems.join("/"))
            }
            _ => name,
        }
    }
}

/// A version of iTunes for Windows
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ITunes {
    pub version: String,
    /// 32-bit installer
    pub url: Option<String>,
    /// 64-bit installer
    #[serde(rename = "64biturl")]
    pub url_64: Option<String>,
    pub releasedate: Option<String>,
}

impl ITunes {
    /// The day it was released
    pub fn released(&self) -> Option<&str> {
        self.releasedate.as_deref()?.get(..10)
    }
}

fn null_as_default<'de, D, T>(deserializer: D) -> std::result::Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}
