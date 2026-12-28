use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ureq::{
    Agent,
    http::{HeaderMap, Method, Request},
};

use super::{
    Error, Result,
    srp::{self, Challenge, Protocol},
};

const AUTH: &str = "https://idmsa.apple.com/appleauth/auth";
const SETUP: &str = "https://setup.icloud.com/setup/ws/1";
const HOME: &str = "https://www.icloud.com";
/// Identifies the icloud.com website to Apple's sign-in service
const WIDGET_KEY: &str = "d39ba9916b7251055b22c7f910e2ea796ee65e98b2ddecea8f5dde8d9d1a815d";
/// Apple's sign-in service only talks to browsers.
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) \
    AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3.1 Safari/605.1.15";
const TIMEOUT: Duration = Duration::from_secs(30);
/// Far above what Apple uses; stops a bad answer from keeping us busy for hours.
const MAX_ITERATIONS: u32 = 10_000_000;
const ACCOUNT_LOCKED: &str = "-20209";

/// Everything needed to stay signed in. The password is not part of it.
#[derive(Default, Serialize, Deserialize)]
struct State {
    account: String,
    client_id: String,
    country: Option<String>,
    session_id: Option<String>,
    auth_attributes: Option<String>,
    scnt: Option<String>,
    session_token: Option<String>,
    trust_token: Option<String>,
    dsid: Option<String>,
    find_my_url: Option<String>,
    cookies: Vec<Value>,
}

/// A signed-in iCloud session, saved to a file.
pub struct Session {
    agent: Agent,
    state: State,
    file: PathBuf,
}

pub enum SignIn {
    Done(Session),
    NeedsCode(TwoFactor),
}

/// A sign-in waiting for a verification code.
pub struct TwoFactor {
    session: Session,
    phones: Vec<Phone>,
    /// Set after a text message was requested
    texted: Option<Phone>,
    pushed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Phone {
    id: Value,
    #[serde(rename = "nonFTEU", skip_serializing_if = "Option::is_none")]
    non_fteu: Option<bool>,
    /// Partly hidden, e.g. `(•••) •••-••12`
    #[serde(rename = "numberWithDialCode", default, skip_serializing)]
    pub number: String,
}

pub(super) struct Reply {
    pub status: u16,
    headers: HeaderMap,
    body: String,
}

impl Reply {
    pub fn json(&self) -> Result<Value> {
        serde_json::from_str(&self.body)
            .map_err(|_| Error::Protocol(format!("status {} without JSON", self.status)))
    }

    /// Turns a reply that was not expected into the most helpful error.
    pub fn into_error(self) -> Error {
        let json = self.json().unwrap_or_default();
        let service_error = &json["serviceErrors"][0];
        let code = match &service_error["code"] {
            Value::String(code) => code.clone(),
            code => code.to_string(),
        };
        if code == ACCOUNT_LOCKED {
            return Error::Account(
                "Apple locked this account for security; unlock it at https://iforgot.apple.com"
                    .into(),
            );
        }
        let message = service_error["message"].as_str().unwrap_or("no details");
        Error::Protocol(format!("status {}: {message}", self.status))
    }
}

impl Session {
    /// Loads the saved session.
    pub fn load(file: &Path) -> Result<Self> {
        let text = match fs::read_to_string(file) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Err(Error::SignInRequired),
            text => text?,
        };
        let state = serde_json::from_str(&text).map_err(|_| Error::SignInRequired)?;
        Self::with_state(file, state)
    }

    fn with_state(file: &Path, state: State) -> Result<Self> {
        let config = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            .build();
        let agent: Agent = config.into();
        let lines: Vec<String> = state.cookies.iter().map(Value::to_string).collect();
        // Cookies that do not load are replaced by signing in with the token.
        let _ = agent
            .cookie_jar_lock()
            .load_json(lines.join("\n").as_bytes());
        Ok(Self {
            agent,
            state,
            file: file.to_owned(),
        })
    }

    pub fn account(&self) -> &str {
        &self.state.account
    }

    /// Starts signing in. The password is only used to compute a proof; it is
    /// neither sent nor saved.
    pub fn sign_in(file: &Path, account: &str, password: &str) -> Result<SignIn> {
        // A token from an earlier sign-in to this account can spare a new code.
        let trust_token = Self::load(file)
            .ok()
            .filter(|old| old.state.account == account)
            .and_then(|old| old.state.trust_token);
        let state = State {
            account: account.to_owned(),
            client_id: new_client_id()?,
            trust_token,
            ..State::default()
        };
        let mut session = Self::with_state(file, state)?;

        let id = session.state.client_id.clone();
        let page = format!(
            "{AUTH}/authorize/signin?frame_id={id}&skVersion=7&iframeid={id}\
             &client_id={WIDGET_KEY}&response_type=code&redirect_uri={HOME}\
             &response_mode=web_message&state={id}&authVersion=latest"
        );
        session.auth(Method::GET, &page, None)?;

        let client = srp::Client::new().map_err(|err| Error::Protocol(err.to_string()))?;
        let reply = session.auth(
            Method::POST,
            &format!("{AUTH}/signin/init"),
            Some(json!({
                "a": BASE64_STANDARD.encode(client.public()),
                "accountName": account,
                "protocols": ["s2k", "s2k_fo"],
            })),
        )?;
        if reply.status != 200 {
            return Err(sign_in_error(reply));
        }
        let body = reply.json()?;
        let bytes = |key: &str| {
            body[key]
                .as_str()
                .and_then(|text| BASE64_STANDARD.decode(text).ok())
                .ok_or_else(|| Error::Protocol(format!("no {key:?} in the sign-in challenge")))
        };
        let (salt, server_public) = (bytes("salt")?, bytes("b")?);
        let challenge = Challenge {
            protocol: match body["protocol"].as_str() {
                Some("s2k") => Protocol::S2k,
                Some("s2k_fo") => Protocol::S2kFo,
                _ => return Err(Error::Protocol("unknown sign-in protocol".into())),
            },
            salt: &salt,
            iterations: body["iteration"]
                .as_u64()
                .and_then(|count| u32::try_from(count).ok())
                .filter(|count| (1..=MAX_ITERATIONS).contains(count))
                .ok_or_else(|| Error::Protocol("invalid iteration count".into()))?,
            server_public: &server_public,
        };
        let proof = client
            .prove(account, password, &challenge)
            .ok_or_else(|| Error::Protocol("unsafe sign-in challenge".into()))?;

        let reply = session.auth(
            Method::POST,
            &format!("{AUTH}/signin/complete?isRememberMeEnabled=true"),
            Some(json!({
                "accountName": account,
                "c": body["c"],
                "m1": BASE64_STANDARD.encode(proof.m1),
                "m2": BASE64_STANDARD.encode(proof.m2),
                "rememberMe": true,
                "trustTokens": session.state.trust_token.iter().collect::<Vec<_>>(),
            })),
        )?;
        match reply.status {
            200 => {
                session.open()?;
                Ok(SignIn::Done(session))
            }
            409 => Ok(SignIn::NeedsCode(TwoFactor::new(session)?)),
            _ => Err(sign_in_error(reply)),
        }
    }

    /// Gets a new iCloud session with the saved sign-in, and saves it.
    pub fn refresh(&mut self) -> Result<()> {
        self.open()
    }

    /// Exchanges the sign-in token for an iCloud session and saves it.
    fn open(&mut self) -> Result<()> {
        let Some(token) = &self.state.session_token else {
            return Err(Error::SignInRequired);
        };
        let body = json!({
            "accountCountryCode": self.state.country,
            "dsWebAuthToken": token,
            "extended_login": true,
            "trustToken": self.state.trust_token.as_deref().unwrap_or_default(),
        });
        let reply = self.service(&format!("{SETUP}/accountLogin"), &body)?;
        match reply.status {
            200 => {}
            401 | 403 | 421 | 450 => return Err(Error::SignInRequired),
            _ => return Err(reply.into_error()),
        }
        let data = reply.json()?;
        if data["domainToUse"].is_string() {
            return Err(Error::Account(
                "accounts from mainland China use a separate iCloud, which is not supported".into(),
            ));
        }
        if data["termsUpdateNeeded"] == true {
            return Err(Error::Account(
                "Apple has new terms for you to accept; sign in at https://www.icloud.com first"
                    .into(),
            ));
        }
        self.state.dsid = data["dsInfo"]["dsid"].as_str().map(str::to_owned);
        self.state.find_my_url = data["webservices"]["findme"]["url"]
            .as_str()
            .map(str::to_owned);
        if self.state.find_my_url.is_none() {
            return Err(Error::Account(
                "Find My is not available for this account".into(),
            ));
        }
        self.save()
    }

    /// Posts to Find My, renewing the session once if it has expired.
    pub(super) fn find_my(&mut self, action: &str, body: &Value) -> Result<Reply> {
        for renewed in [false, true] {
            let base = self
                .state
                .find_my_url
                .as_deref()
                .ok_or(Error::SignInRequired)?;
            let url = format!(
                "{base}/fmipservice/client/web/{action}?clientBuildNumber=2534Project66\
                 &clientMasteringNumber=2534B22&clientId={}&dsid={}",
                self.state.client_id,
                self.state.dsid.as_deref().unwrap_or_default()
            );
            let reply = self.service(&url, body)?;
            match reply.status {
                200 => return Ok(reply),
                401 | 403 | 421 | 450 if !renewed => self.open()?,
                401 | 403 | 421 | 450 => break,
                _ => return Err(reply.into_error()),
            }
        }
        Err(Error::SignInRequired)
    }

    /// Ends the session at Apple and deletes the saved sign-in. The result tells
    /// whether Apple confirmed.
    pub fn sign_out(self) -> Result<bool> {
        let url = format!(
            "{SETUP}/logout?clientId={}&dsid={}",
            self.state.client_id,
            self.state.dsid.as_deref().unwrap_or_default()
        );
        let body = json!({"trustBrowser": false, "allBrowsers": false});
        let confirmed = self
            .service(&url, &body)
            .and_then(|reply| reply.json())
            .is_ok_and(|reply| reply["success"] == true);
        Self::forget(&self.file)?;
        Ok(confirmed)
    }

    /// Deletes the saved sign-in.
    pub fn forget(file: &Path) -> Result<()> {
        match fs::remove_file(file) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err.into()),
            _ => Ok(()),
        }
    }

    fn save(&mut self) -> Result<()> {
        let mut cookies = Vec::new();
        self.agent.cookie_jar_lock().save_json(&mut cookies)?;
        self.state.cookies = serde_json::Deserializer::from_slice(&cookies)
            .into_iter()
            .filter_map(std::result::Result::ok)
            .collect();

        let folder = self.file.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder)?;
        // Readable by the user only, and never half written.
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(&serde_json::to_vec(&self.state).map_err(io::Error::other)?)?;
        file.persist(&self.file).map_err(|err| err.error)?;
        Ok(())
    }

    /// A request to Apple's sign-in service, which tracks its state in headers.
    fn auth(&mut self, method: Method, url: &str, body: Option<Value>) -> Result<Reply> {
        let state = &self.state;
        let client_info =
            json!({"U": USER_AGENT, "L": "en-US", "Z": "GMT+00:00", "V": "1.1", "F": ""})
                .to_string();
        let mut headers = vec![
            ("Accept", "application/json, text/javascript"),
            ("Origin", HOME),
            ("Referer", "https://idmsa.apple.com"),
            ("X-Apple-OAuth-Client-Id", WIDGET_KEY),
            ("X-Apple-OAuth-Client-Type", "firstPartyAuth"),
            ("X-Apple-OAuth-Redirect-URI", HOME),
            ("X-Apple-OAuth-Require-Grant-Code", "true"),
            ("X-Apple-OAuth-Response-Mode", "web_message"),
            ("X-Apple-OAuth-Response-Type", "code"),
            ("X-Apple-OAuth-State", state.client_id.as_str()),
            ("X-Apple-Frame-Id", state.client_id.as_str()),
            ("X-Apple-Widget-Key", WIDGET_KEY),
            ("X-Apple-FD-Client-Info", client_info.as_str()),
        ];
        for (name, value) in [
            ("scnt", &state.scnt),
            ("X-Apple-ID-Session-Id", &state.session_id),
            ("X-Apple-Auth-Attributes", &state.auth_attributes),
        ] {
            if let Some(value) = value {
                headers.push((name, value));
            }
        }
        let reply = self.send(method, url, &headers, body.as_ref())?;

        let state = &mut self.state;
        for (name, slot) in [
            ("scnt", &mut state.scnt),
            ("X-Apple-ID-Session-Id", &mut state.session_id),
            ("X-Apple-Auth-Attributes", &mut state.auth_attributes),
            ("X-Apple-ID-Account-Country", &mut state.country),
            ("X-Apple-Session-Token", &mut state.session_token),
            ("X-Apple-TwoSV-Trust-Token", &mut state.trust_token),
        ] {
            if let Some(value) = reply.headers.get(name).and_then(|v| v.to_str().ok()) {
                *slot = Some(value.to_owned());
            }
        }
        Ok(reply)
    }

    fn service(&self, url: &str, body: &Value) -> Result<Reply> {
        let referer = format!("{HOME}/");
        let headers = [("Origin", HOME), ("Referer", referer.as_str())];
        self.send(Method::POST, url, &headers, Some(body))
    }

    fn send(
        &self,
        method: Method,
        url: &str,
        headers: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Result<Reply> {
        let mut request = Request::builder().method(&method).uri(url);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let invalid = |err: ureq::http::Error| Error::Protocol(err.to_string());
        let mut response = match body {
            Some(body) => {
                let request = request
                    .header("Content-Type", "application/json")
                    .body(body.to_string())
                    .map_err(invalid)?;
                self.agent.run(request)?
            }
            // Without a length, servers refuse a PUT.
            None if method == Method::PUT => self.agent.run(request.body("").map_err(invalid)?)?,
            None => self.agent.run(request.body(()).map_err(invalid)?)?,
        };
        Ok(Reply {
            status: response.status().as_u16(),
            headers: response.headers().clone(),
            body: response.body_mut().read_to_string()?,
        })
    }
}

impl TwoFactor {
    fn new(mut session: Session) -> Result<Self> {
        let options = session.auth(Method::GET, AUTH, None)?.json()?;
        if options["fsaChallenge"].is_object() {
            return Err(Error::Account(
                "this account requires a security key, which is not supported".into(),
            ));
        }
        let mut two_factor = Self {
            session,
            phones: phones(&options),
            texted: None,
            pushed: false,
        };
        // Codes can still come by text message.
        two_factor.pushed = two_factor.push().is_ok();
        Ok(two_factor)
    }

    /// Asks Apple to show a code on the trusted devices. Since 2026 none appears
    /// without this.
    pub fn push(&mut self) -> Result<()> {
        let url = format!("{AUTH}/verify/trusteddevice/securitycode");
        let reply = self.session.auth(Method::PUT, &url, None)?;
        if !(200..300).contains(&reply.status) {
            return Err(reply.into_error());
        }
        self.texted = None;
        Ok(())
    }

    /// Whether Apple agreed to show a code on the trusted devices
    pub fn pushed(&self) -> bool {
        self.pushed
    }

    /// Numbers that can receive a code by text message
    pub fn phones(&self) -> &[Phone] {
        &self.phones
    }

    pub fn send_text(&mut self, phone: &Phone) -> Result<()> {
        let body = json!({"phoneNumber": phone, "mode": "sms"});
        let reply = self
            .session
            .auth(Method::PUT, &format!("{AUTH}/verify/phone"), Some(body))?;
        if !(200..300).contains(&reply.status) {
            return Err(reply.into_error());
        }
        self.texted = Some(phone.clone());
        Ok(())
    }

    /// Completes the sign-in with the code from a text message, if one was
    /// requested, or else from a trusted device. A wrong code may be retried.
    pub fn submit(&mut self, code: &str) -> Result<()> {
        let mut body = json!({"securityCode": {"code": code}});
        let path = match &self.texted {
            Some(phone) => {
                body["phoneNumber"] = json!(phone);
                body["mode"] = "sms".into();
                "phone"
            }
            None => "trusteddevice",
        };
        let reply = self.session.auth(
            Method::POST,
            &format!("{AUTH}/verify/{path}/securitycode"),
            Some(body),
        )?;
        let accepted = match reply.status {
            200..=299 => true,
            // Apple also answers like this to codes that it accepts.
            409 => reply
                .json()
                .is_ok_and(|body| body["securityCode"]["valid"] == true),
            412 => reply.headers.contains_key("X-Apple-Repair-Session-Token"),
            _ => false,
        };
        if accepted {
            Ok(())
        } else if (400..500).contains(&reply.status) {
            match reply.into_error() {
                Error::Protocol(_) => Err(Error::WrongCode),
                err => Err(err),
            }
        } else {
            Err(reply.into_error())
        }
    }

    /// Call after [`submit`](Self::submit): has Apple remember this computer and
    /// opens the session.
    pub fn finish(mut self) -> Result<Session> {
        let reply = self
            .session
            .auth(Method::GET, &format!("{AUTH}/2sv/trust"), None)?;
        if !(200..300).contains(&reply.status) {
            return Err(reply.into_error());
        }
        self.session.open()?;
        Ok(self.session)
    }
}

/// Apple moves this list around; the last place is from 2026.
fn phones(options: &Value) -> Vec<Phone> {
    let mut phones: Vec<Phone> = Vec::new();
    for root in [options, &options["direct"]["twoSV"]] {
        for source in [
            root,
            &root["phoneNumberVerification"],
            &root["bridgeInitiateData"]["phoneNumberVerification"],
        ] {
            let single = std::slice::from_ref(&source["trustedPhoneNumber"]);
            let list = source["trustedPhoneNumbers"].as_array();
            for phone in list.map_or(single, Vec::as_slice) {
                if let Ok(phone) = Phone::deserialize(phone)
                    && !phones.iter().any(|known| known.id == phone.id)
                {
                    phones.push(phone);
                }
            }
        }
    }
    phones
}

fn sign_in_error(reply: Reply) -> Error {
    match (reply.status, reply.into_error()) {
        (_, err @ Error::Account(_)) => err,
        (401 | 403, _) => Error::WrongPassword,
        (412, _) => Error::Account(
            "Apple wants you to review your account; sign in at https://account.apple.com first"
                .into(),
        ),
        (_, err) => err,
    }
}

fn new_client_id() -> Result<String> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|err| Error::Protocol(err.to_string()))?;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!(
        "auth-{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

#[cfg(test)]
mod tests {
    use std::{io::Read, net::TcpListener, thread};

    use super::*;

    #[test]
    fn finds_the_phones_wherever_apple_puts_them() {
        let list = json!({"trustedPhoneNumbers": [{"id": 2, "numberWithDialCode": "+1 *** 12"}]});
        for options in [
            list.clone(),
            json!({"phoneNumberVerification": list}),
            json!({"bridgeInitiateData": {"phoneNumberVerification": list}}),
            json!({"direct": {"twoSV": {"bridgeInitiateData": {"phoneNumberVerification": list}}}}),
        ] {
            assert_eq!(phones(&options).len(), 1, "{options}");
        }
        assert!(phones(&json!({})).is_empty());
    }

    #[test]
    fn a_put_without_a_body_has_a_length() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let mut stream = listener.accept().unwrap().0;
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            stream
                .write_all(b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
            String::from_utf8(request).unwrap().to_lowercase()
        });
        let session = Session::with_state(Path::new("unused"), State::default()).unwrap();
        let reply = session.send(Method::PUT, &url, &[], None).unwrap();
        assert_eq!(reply.status, 202);
        let request = server.join().unwrap();
        assert!(request.starts_with("put / "), "{request}");
        assert!(request.contains("content-length: 0"), "{request}");
    }
}
