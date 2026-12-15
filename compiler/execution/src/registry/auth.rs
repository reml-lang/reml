//! レジストリを選択し、URLで範囲を限定した資格情報を扱う。

mod browser;

use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::Read,
    path::Path,
    time::{Duration, SystemTime},
};
use url::{Host, Url};

const SESSION_URL: &str = "REML_REGISTRY_SESSION_URL";
const SESSION_TOKEN: &str = "REML_REGISTRY_SESSION_TOKEN";
const SESSION_EXPIRY: &str = "REML_REGISTRY_SESSION_EXPIRES";

pub fn destination(input: &str, config: Option<&Path>) -> Result<Url, String> {
    if input.contains("://") {
        return registry_url(input);
    }
    let default = user_config_path("registries.toml");
    let path = config
        .or(default.as_deref())
        .ok_or("registry.config.unavailable")?;
    let config = fs::read_to_string(path)
        .map_err(|_| "registry.config.unavailable")?
        .parse::<toml_edit::DocumentMut>()
        .map_err(|_| "registry.config.invalid")?;
    let value = config
        .get("registries")
        .and_then(|entries| entries.get(input))
        .and_then(toml_edit::Item::as_str)
        .ok_or("registry.alias.unknown")?;
    registry_url(value)
}

pub(crate) fn registry_url(input: &str) -> Result<Url, String> {
    let url = transport_url(input)?;
    if url.query().is_some() {
        return Err("registry.url.invalid".into());
    }
    Ok(url)
}

pub(super) fn transport_url(input: &str) -> Result<Url, String> {
    let url = Url::parse(input).map_err(|_| "registry.url.invalid")?;
    if !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !valid_endpoint(&url)
    {
        return Err("registry.url.invalid".into());
    }
    Ok(url)
}

fn valid_endpoint(url: &Url) -> bool {
    url.host().is_some() && (url.scheme() == "https" || is_loopback(url))
}

pub fn is_loopback(url: &Url) -> bool {
    url.scheme() == "http"
        && match url.host() {
            Some(Host::Ipv4(address)) => address.is_loopback(),
            Some(Host::Ipv6(address)) => address.is_loopback(),
            Some(Host::Domain("localhost")) => true,
            _ => false,
        }
}

pub fn user_config_path(file: &str) -> Option<std::path::PathBuf> {
    env::var_os("REML_CONFIG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
                .map(|home| std::path::PathBuf::from(home).join(".reml"))
        })
        .map(|dir| dir.join(file))
}

#[derive(Serialize, Deserialize)]
pub struct Credential {
    pub access_token: String,
    pub expires_at_unix: u64,
}

impl Credential {
    fn validate(&self, max_seconds: Option<u64>) -> Result<(), String> {
        if !valid_secret(&self.access_token) {
            return Err("registry.auth.response_invalid".into());
        }
        let remaining = self.expires_at_unix.saturating_sub(unix_now()?);
        if remaining == 0 || max_seconds.is_some_and(|maximum| remaining > maximum) {
            return Err("registry.auth.expiry_invalid".into());
        }
        Ok(())
    }

    pub fn command_environment(&self, command: &mut std::process::Command, url: &Url) {
        command
            .env(SESSION_URL, url.as_str())
            .env(SESSION_TOKEN, &self.access_token)
            .env(SESSION_EXPIRY, self.expires_at_unix.to_string());
    }
}

pub fn valid_secret(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_graphic())
}

fn unix_now() -> Result<u64, String> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|time| time.as_secs())
        .map_err(|_| "registry.auth.clock_invalid".into())
}

pub fn credential(url: &Url) -> Option<String> {
    if env::var(SESSION_URL).ok().as_deref() == Some(url.as_str()) {
        if let (Ok(access_token), Some(expires_at_unix)) = (
            env::var(SESSION_TOKEN),
            env::var(SESSION_EXPIRY)
                .ok()
                .and_then(|value| value.parse().ok()),
        ) {
            let credential = Credential {
                access_token,
                expires_at_unix,
            };
            if credential.validate(None).is_ok() {
                return Some(credential.access_token);
            }
        }
    }
    if url.scheme() != "https" {
        return None;
    }
    saved(url).map(|credential| credential.access_token)
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn vault_entry(url: &Url) -> Result<keyring::Entry, String> {
    keyring::Entry::new("reml.registry", url.as_str())
        .map_err(|_| "registry.auth.vault_unavailable".into())
}

pub fn save(url: &Url, credential: &Credential) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        save_entry(&vault_entry(url)?, credential)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = (url, credential);
        Err("registry.auth.vault_unavailable".into())
    }
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn save_entry(entry: &keyring::Entry, credential: &Credential) -> Result<(), String> {
    let value = serde_json::to_string(credential).map_err(|_| "registry.auth.vault_unavailable")?;
    entry
        .set_password(&value)
        .map_err(|_| "registry.auth.vault_unavailable".into())
}

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
fn read_entry(entry: &keyring::Entry) -> Option<Credential> {
    let credential: Credential = serde_json::from_str(&entry.get_password().ok()?).ok()?;
    credential.validate(None).ok()?;
    Some(credential)
}

fn saved(url: &Url) -> Option<Credential> {
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        read_entry(&vault_entry(url).ok()?)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = url;
        None
    }
}

#[derive(Serialize)]
#[serde(tag = "method", rename_all = "snake_case")]
pub enum Exchange<'a> {
    Pat,
    CiOidc,
    Oidc {
        code: &'a str,
        code_verifier: &'a str,
        redirect_uri: &'a str,
        nonce: &'a str,
    },
}

pub fn exchange(
    registry: &Url,
    request: Exchange<'_>,
    supplied_secret: Option<&str>,
) -> Result<Credential, String> {
    if supplied_secret.is_some_and(|secret| !valid_secret(secret)) {
        return Err("registry.auth.secret_invalid".into());
    }
    let maximum_ttl = matches!(request, Exchange::CiOidc).then_some(15 * 60);
    let body = serde_json::to_vec(&request).map_err(|_| "registry.auth.request_invalid")?;
    let response = request_json(registry, "auth/session", Some(&body), supplied_secret)?;
    let credential: Credential =
        serde_json::from_slice(&response).map_err(|_| "registry.auth.response_invalid")?;
    credential.validate(maximum_ttl)?;
    Ok(credential)
}

pub use browser::authenticate;

fn request_json(
    registry: &Url,
    suffix: &str,
    payload: Option<&[u8]>,
    secret: Option<&str>,
) -> Result<Vec<u8>, String> {
    let url = format!("{}/{suffix}", registry.as_str().trim_end_matches('/'));
    let method = if payload.is_some() { "POST" } else { "GET" };
    let response = request(method, &url, payload, secret).map_err(|error| match error {
        ureq::Error::Status(401 | 403, _) => "registry.auth.denied",
        _ => "registry.auth.request_failed",
    })?;
    if response.status() != 200 {
        return Err("registry.auth.response_invalid".into());
    }
    let mut body = Vec::new();
    let maximum = 64 * 1024;
    response
        .into_reader()
        .take(maximum + 1)
        .read_to_end(&mut body)
        .map_err(|_| "registry.auth.response_invalid")?;
    if body.len() as u64 > maximum {
        return Err("registry.auth.response_invalid".into());
    }
    Ok(body)
}

pub(super) fn request(
    method: &str,
    url: &str,
    payload: Option<&[u8]>,
    secret: Option<&str>,
) -> Result<ureq::Response, ureq::Error> {
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(20))
        .build();
    let mut request = agent.request(method, url);
    if let Some(secret) = secret {
        request = request.set("Authorization", &format!("Bearer {secret}"));
    }
    match payload {
        Some(payload) => request
            .set("Content-Type", "application/json")
            .send_bytes(payload),
        None => request.call(),
    }
}

#[cfg(all(
    test,
    any(target_os = "macos", target_os = "windows", target_os = "linux")
))]
mod tests {
    use super::*;

    #[test]
    fn vault_credential_retains_expiry_and_expired_values_are_not_reused() {
        let entry =
            keyring::Entry::new_with_credential(Box::new(keyring::mock::MockCredential::default()));
        let expires_at_unix = unix_now().unwrap() + 300;
        let mut credential = Credential {
            access_token: "fixture-token".into(),
            expires_at_unix,
        };
        save_entry(&entry, &credential).unwrap();
        let saved = read_entry(&entry).unwrap();
        assert_eq!(saved.expires_at_unix, expires_at_unix);
        assert_eq!(saved.access_token, credential.access_token);
        credential.expires_at_unix = 0;
        save_entry(&entry, &credential).unwrap();
        assert!(read_entry(&entry).is_none());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn keychain_entry_is_scoped_to_the_resolved_registry_url() {
        let url = Url::parse("https://fixture.invalid/path").unwrap();
        let entry = vault_entry(&url).unwrap();
        let native = entry
            .get_credential()
            .downcast_ref::<keyring::macos::MacCredential>()
            .unwrap();
        assert_eq!(native.service, "reml.registry");
        assert_eq!(native.account, url.as_str());
    }
}
