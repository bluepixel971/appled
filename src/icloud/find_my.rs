use std::{collections::HashMap, thread, time::Duration};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Error, Result, Session};

/// How long devices get to report where they are
const LOCATE_WAIT: Duration = Duration::from_secs(5);

/// The Find My service of a signed-in account.
pub struct FindMy {
    session: Session,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct RemoteDevice {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    /// E.g. `iPhone 13 Pro`
    #[serde(default, rename(deserialize = "deviceDisplayName"))]
    pub model: Option<String>,
    /// E.g. `iPhone14,2`
    #[serde(default, rename(deserialize = "rawDeviceModel"))]
    pub identifier: Option<String>,
    /// From 0 to 1
    #[serde(default)]
    pub battery_level: Option<f64>,
    #[serde(default)]
    pub battery_status: Option<String>,
    #[serde(default)]
    pub device_status: Option<String>,
    #[serde(default)]
    pub location: Option<Location>,
    #[serde(default)]
    pub lost_mode_capable: Option<bool>,
    #[serde(default, skip_serializing)]
    features: Option<HashMap<String, Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all(deserialize = "camelCase"))]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
    /// In meters
    #[serde(default)]
    pub horizontal_accuracy: Option<f64>,
    /// Milliseconds since 1970
    #[serde(default)]
    pub time_stamp: Option<i64>,
    #[serde(default)]
    pub is_old: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Online,
    Offline,
    Unknown,
}

impl RemoteDevice {
    pub fn status(&self) -> Status {
        match self.device_status.as_deref() {
            Some("200") => Status::Online,
            Some("201") => Status::Offline,
            _ => Status::Unknown,
        }
    }

    fn supports(&self, feature: &str) -> bool {
        self.features
            .as_ref()
            .is_some_and(|features| features.get(feature) == Some(&Value::Bool(true)))
    }
}

impl FindMy {
    pub fn new(session: Session) -> Self {
        Self { session }
    }

    /// The account's devices. With `locate`, asks them to report where they are
    /// now, instead of returning the last known location.
    pub fn devices(&mut self, family: bool, locate: bool) -> Result<Vec<RemoteDevice>> {
        let mut request = json!({
            "clientContext": {
                "appName": "iCloud Find (Web)",
                "appVersion": "2.0",
                "apiVersion": "3.0",
                "deviceListVersion": 1,
                "fmly": family,
                "timezone": "US/Pacific",
                "inactiveTime": 0,
            },
        });
        let mut reply = self.session.find_my("initClient", &request)?.json()?;
        if locate {
            request["serverContext"] = reply["serverContext"].take();
            request["serverContext"]["theftLoss"] = Value::Null;
            request["isUpdatingAllLocations"] = true.into();
            request["clientContext"]["shouldLocate"] = true.into();
            request["clientContext"]["selectedDevice"] = "all".into();
            // The first request asks the devices, the second collects the answers.
            self.session.find_my("refreshClient", &request)?;
            thread::sleep(LOCATE_WAIT);
            reply = self.session.find_my("refreshClient", &request)?.json()?;
        }
        match reply["content"].take() {
            Value::Null => Ok(Vec::new()),
            content => serde_json::from_value(content)
                .map_err(|err| Error::Protocol(format!("device list: {err}"))),
        }
    }

    pub fn play_sound(&mut self, device: &RemoteDevice) -> Result<()> {
        if !device.supports("SND") {
            return Err(Error::Unsupported("playing a sound"));
        }
        let body = json!({
            "device": device.id,
            "subject": "Find My iPhone Alert",
            "clientContext": {"fmly": true},
        });
        self.act("playSound", &body)
    }

    pub fn show_message(&mut self, device: &RemoteDevice, text: &str, sound: bool) -> Result<()> {
        if !device.supports("MSG") {
            return Err(Error::Unsupported("messages"));
        }
        let body = json!({
            "device": device.id,
            "subject": "Find My iPhone Alert",
            "userText": true,
            "text": text,
            "sound": sound,
            "vibrate": false,
            "strobe": false,
        });
        self.act("sendMessage", &body)
    }

    /// Locks the device and shows a message with a number to call.
    pub fn lost_mode(&mut self, device: &RemoteDevice, phone: &str, text: &str) -> Result<()> {
        if device.lost_mode_capable != Some(true) {
            return Err(Error::Unsupported("lost mode"));
        }
        let body = json!({
            "device": device.id,
            "text": text,
            "userText": true,
            "ownerNbr": phone,
            "lostModeEnabled": true,
            "trackingEnabled": true,
            "passcode": "",
        });
        self.act("lostDevice", &body)
    }

    fn act(&mut self, action: &str, body: &Value) -> Result<()> {
        self.session.find_my(action, body).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_devices_with_missing_details() {
        let devices: Vec<RemoteDevice> = serde_json::from_value(json!([
            {"id": "a", "name": "Phone", "deviceDisplayName": "iPhone 13 Pro",
             "rawDeviceModel": "iPhone14,2", "batteryLevel": 0.5, "deviceStatus": "200",
             "features": {"SND": true, "MSG": false}, "lostModeCapable": true,
             "location": {"latitude": 1.5, "longitude": 2, "timeStamp": 1_700_000_000_000_i64}},
            {"id": "b", "location": null, "features": null, "batteryLevel": null}
        ]))
        .unwrap();
        assert_eq!(devices[0].status(), Status::Online);
        assert!(devices[0].supports("SND") && !devices[0].supports("MSG"));
        assert_eq!(devices[1].status(), Status::Unknown);
        assert!(!devices[1].supports("SND"));
    }
}
