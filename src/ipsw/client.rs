use std::time::Duration;

use serde::{Deserialize, de::DeserializeOwned};
use ureq::Agent;

use super::{Device, DeviceFirmwares, Error, FirmwareKind, ITunes, ReleaseDay, Result, systems};

const BASE_URL: &str = "https://api.ipsw.me/v4";
const TIMEOUT: Duration = Duration::from_secs(60);
/// OTA lists run to several megabytes, close to ureq's 10 MB default.
const MAX_BODY: u64 = 64 * 1024 * 1024;

pub struct Client {
    agent: Agent,
}

impl Default for Client {
    fn default() -> Self {
        Self::new()
    }
}

impl Client {
    pub fn new() -> Self {
        let config = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .user_agent(concat!("appled/", env!("CARGO_PKG_VERSION")))
            .build();
        Self {
            agent: config.into(),
        }
    }

    /// Every device ipsw.me knows about.
    pub fn devices(&self) -> Result<Vec<Device>> {
        self.get("/devices")
    }

    /// All firmwares of one kind for a device identifier such as `iPhone14,2`.
    pub fn firmwares(&self, identifier: &str, kind: FirmwareKind) -> Result<DeviceFirmwares> {
        if !is_identifier(identifier) {
            return Err(Error::InvalidInput(identifier.to_owned()));
        }
        self.get(&format!("/device/{identifier}?type={}", kind.as_str()))
    }

    /// The identifier for a model number such as `A2483`. This is the lookup
    /// behind <https://ipsw.me/device-finder/>.
    pub fn identify(&self, model_number: &str) -> Result<String> {
        #[derive(Deserialize)]
        struct Model {
            identifier: String,
        }

        if !is_model_number(model_number) {
            return Err(Error::InvalidInput(model_number.to_owned()));
        }
        let model: Model = self.get(&format!("/model/{model_number}"))?;
        Ok(model.identifier)
    }

    /// Releases for all platforms, grouped by day.
    pub fn releases(&self) -> Result<Vec<ReleaseDay>> {
        let mut days: Vec<ReleaseDay> = self.get("/releases")?;
        systems::fill_in(&mut days);
        Ok(days)
    }

    /// iTunes versions for Windows, newest first. The list ends with 12.9 of 2018.
    pub fn itunes(&self) -> Result<Vec<ITunes>> {
        self.get("/itunes/windows")
    }

    fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let body = self
            .agent
            .get(format!("{BASE_URL}{path}"))
            .call()
            .map_err(Error::Http)?
            .body_mut()
            .with_config()
            .limit(MAX_BODY)
            .read_to_string()
            .map_err(Error::Http)?;
        decode(&body)
    }
}

/// Whether `text` looks like the number printed on a device, e.g. `A2483`.
pub fn is_model_number(text: &str) -> bool {
    text.strip_prefix(['A', 'a'])
        .is_some_and(|digits| digits.len() >= 2 && digits.bytes().all(|b| b.is_ascii_digit()))
}

fn is_identifier(text: &str) -> bool {
    // Also keeps anything that would need URL escaping out of the path.
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b',' | b'-' | b'_'))
}

fn decode<T: DeserializeOwned>(body: &str) -> Result<T> {
    // Failures arrive as plain text with status 200.
    if !body.trim_start().starts_with(['{', '[']) {
        return Err(Error::Api(body.trim().chars().take(200).collect()));
    }
    serde_json::from_str(body).map_err(Error::Decode)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_ipsw_with_null_date() {
        let device: DeviceFirmwares = decode(
            r#"{"name":"iPhone 13 Pro","identifier":"iPhone14,2","cpid":33040,"firmwares":[
                {"identifier":"iPhone14,2","version":"15.0","buildid":"19A346","sha1sum":"c6",
                 "md5sum":"64","sha256sum":"","filesize":6569169749,"url":"https://x/y.ipsw",
                 "releasedate":null,"uploaddate":"2021-09-17T01:08:13Z","signed":false}]}"#,
        )
        .unwrap();
        assert_eq!(device.firmwares[0].filesize, 6_569_169_749);
        assert_eq!(device.firmwares[0].releasedate, None);
        assert_eq!(device.firmwares[0].display_version(), "15.0");
    }

    #[test]
    fn decodes_ota_and_hides_dummy_version_prefix() {
        let device: DeviceFirmwares = decode(
            r#"{"name":"iPhone 13 Pro","identifier":"iPhone14,2","firmwares":[
                {"identifier":"iPhone14,2","buildid":"24C6101","version":"9.9.27.3.1",
                 "url":"https://x/y.zip","filesize":1,"prerequisitebuildid":"",
                 "prerequisiteversion":"","releasetype":"Beta","uploaddate":null,
                 "releasedate":null,"marketingversion":null,"signed":true}]}"#,
        )
        .unwrap();
        assert_eq!(device.firmwares[0].display_version(), "27.3.1");
    }

    #[test]
    fn null_firmwares_is_an_empty_list() {
        let device: DeviceFirmwares =
            decode(r#"{"name":"Watch","identifier":"Watch1,1","firmwares":null}"#).unwrap();
        assert!(device.firmwares.is_empty());
    }

    #[test]
    fn plain_text_is_an_api_error() {
        let result: Result<Vec<Device>> = decode("An error occurred.\n");
        assert!(matches!(result, Err(Error::Api(message)) if message == "An error occurred."));
    }

    #[test]
    fn recognises_model_numbers() {
        assert!(is_model_number("A2483") && is_model_number("a1332"));
        for bad in ["A", "A1", "iPhone14,2", "A24x3", "2483", "A2483/../x"] {
            assert!(!is_model_number(bad), "{bad}");
        }
    }

    #[test]
    fn rejects_bad_input_without_a_request() {
        let client = Client::new();
        assert!(matches!(
            client.firmwares("../devices", FirmwareKind::Ipsw),
            Err(Error::InvalidInput(_))
        ));
        assert!(matches!(
            client.identify("MLTP3"),
            Err(Error::InvalidInput(_))
        ));
    }
}
