//! 接続先の範囲を検証し、再試行できる通信失敗を区別する。

use super::plugin_models::RemotePluginRegistryResponse;
use super::remote_paths::percent_encode_query_value;
use reml_runtime_core::config::manifest::AuthConfig;
use std::{error::Error, io, time::Duration};
use url::Url;

pub(super) const REMOTE_REGISTRY_MAX_ATTEMPTS: usize = 3;
pub(super) const REMOTE_REGISTRY_BACKOFF_BASE_MS: u64 = 20;

pub(super) struct ScopedRegistryAuth<'a> {
    base: Url,
    token: Option<&'a str>,
}

impl<'a> ScopedRegistryAuth<'a> {
    pub(super) fn new(
        base: &str,
        upstream: &str,
        auth: Option<&'a AuthConfig>,
    ) -> Result<Self, String> {
        let base = endpoint(base)?;
        let upstream = endpoint(upstream)?;
        let token = auth.and_then(|auth| {
            auth.tokens_by_url
                .iter()
                .find(|(url, _)| endpoint(url).is_ok_and(|url| url == base))
                .map(|(_, token)| token.as_str())
                .or_else(|| {
                    (base == upstream)
                        .then_some(auth.token.as_deref())
                        .flatten()
                })
        });
        if token.is_some_and(|token| {
            token.is_empty() || !token.bytes().all(|byte| byte.is_ascii_graphic())
        }) {
            return Err("registry.auth.token_invalid".into());
        }
        Ok(Self { base, token })
    }

    fn token_for(&self, request: &Url) -> Option<&str> {
        let prefix = self.base.path().trim_end_matches('/');
        let in_scope = request.path() == prefix
            || request
                .path()
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'));
        (request.origin() == self.base.origin() && in_scope)
            .then_some(self.token)
            .flatten()
    }
}

#[derive(Debug)]
pub(super) struct RemoteRegistryFetchError {
    pub(super) retryable: bool,
    pub(super) message: String,
}

impl std::fmt::Display for RemoteRegistryFetchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for RemoteRegistryFetchError {}

pub(super) enum RegistryResponse {
    Document {
        document: RemotePluginRegistryResponse,
        etag: Option<String>,
    },
    NotModified,
}

pub(super) fn fetch_remote_registry_response(
    agent: &ureq::Agent,
    base: &str,
    plugin_ref: &str,
    auth: &ScopedRegistryAuth<'_>,
    etag: Option<&str>,
) -> Result<RegistryResponse, RemoteRegistryFetchError> {
    let url = format!(
        "{}/plugins/resolve?ref={}",
        base.trim_end_matches('/'),
        percent_encode_query_value(plugin_ref)
    );
    let response = fetch_response(agent, &url, auth, etag)?;
    if response.status() == 304 {
        return Ok(RegistryResponse::NotModified);
    }
    let etag = response
        .header("ETag")
        .filter(|value| {
            !value.is_empty()
                && value.len() <= 1024
                && value.bytes().all(|byte| byte.is_ascii_graphic())
        })
        .map(str::to_owned);
    let bytes = read_response_body(response, &url)?;
    let document = serde_json::from_slice(&bytes).map_err(|error| RemoteRegistryFetchError {
        retryable: false,
        message: format!("registry response JSON の解析に失敗しました: {error}"),
    })?;
    Ok(RegistryResponse::Document { document, etag })
}

pub(super) fn fetch_remote_text(
    agent: &ureq::Agent,
    url: &str,
    auth: &ScopedRegistryAuth<'_>,
) -> Result<String, RemoteRegistryFetchError> {
    String::from_utf8(fetch_remote_bytes(agent, url, auth)?).map_err(|error| {
        RemoteRegistryFetchError {
            retryable: false,
            message: format!("remote response は UTF-8 text である必要があります: {error}"),
        }
    })
}

pub(super) fn fetch_remote_bytes(
    agent: &ureq::Agent,
    url: &str,
    auth: &ScopedRegistryAuth<'_>,
) -> Result<Vec<u8>, RemoteRegistryFetchError> {
    let response = fetch_response(agent, url, auth, None)?;
    read_response_body(response, url)
}

fn endpoint(value: &str) -> Result<Url, String> {
    let mut url = Url::parse(value).map_err(|_| "registry.url.invalid")?;
    if url.query().is_some() || url.fragment().is_some() || !supported_url(&url) {
        return Err("registry.url.invalid".into());
    }
    let path = url.path().trim_end_matches('/').to_string();
    url.set_path(&path);
    Ok(url)
}

fn supported_url(url: &Url) -> bool {
    url.username().is_empty()
        && url.password().is_none()
        && match url.scheme() {
            "https" => url.host().is_some(),
            "http" => match url.host() {
                Some(url::Host::Ipv4(address)) => address.is_loopback(),
                Some(url::Host::Ipv6(address)) => address.is_loopback(),
                Some(url::Host::Domain("localhost")) => true,
                _ => false,
            },
            _ => false,
        }
}

fn fetch_response(
    agent: &ureq::Agent,
    url: &str,
    auth: &ScopedRegistryAuth<'_>,
    etag: Option<&str>,
) -> Result<ureq::Response, RemoteRegistryFetchError> {
    let target =
        Url::parse(url)
            .ok()
            .filter(supported_url)
            .ok_or_else(|| RemoteRegistryFetchError {
                retryable: false,
                message: "registry.url.invalid".into(),
            })?;
    for attempt in 0..REMOTE_REGISTRY_MAX_ATTEMPTS {
        let mut request = agent.get(target.as_str());
        if let Some(token) = auth.token_for(&target) {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        if let Some(etag) = etag {
            request = request.set("If-None-Match", etag);
        }
        let failure = match request.call() {
            Ok(response)
                if response.status() == 200 || response.status() == 304 && etag.is_some() =>
            {
                return Ok(response)
            }
            Ok(response) => status_error(response.status(), &target),
            Err(ureq::Error::Status(status, _)) => status_error(status, &target),
            Err(ureq::Error::Transport(error)) => RemoteRegistryFetchError {
                retryable: retryable_transport(&error),
                message: format!(
                    "remote request transport error: {} ({:?})",
                    display_url(&target),
                    error.kind()
                ),
            },
        };
        if !failure.retryable || attempt + 1 == REMOTE_REGISTRY_MAX_ATTEMPTS {
            return Err(failure);
        }
        std::thread::sleep(Duration::from_millis(
            REMOTE_REGISTRY_BACKOFF_BASE_MS.saturating_mul(1_u64 << attempt),
        ));
    }
    unreachable!("通信試行は上限で終了する")
}

fn retryable_transport(error: &ureq::Transport) -> bool {
    if error.kind() == ureq::ErrorKind::Dns {
        return true;
    }
    let mut source = error.source();
    while let Some(cause) = source {
        if let Some(error) = cause.downcast_ref::<io::Error>() {
            return matches!(
                error.kind(),
                io::ErrorKind::TimedOut
                    | io::ErrorKind::WouldBlock
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::UnexpectedEof
                    | io::ErrorKind::BrokenPipe
            );
        }
        source = cause.source();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeout_is_retryable_and_invalid_transport_data_is_terminal() {
        for (kind, retryable) in [
            (io::ErrorKind::TimedOut, true),
            (io::ErrorKind::InvalidData, false),
        ] {
            let ureq::Error::Transport(error) = ureq::Error::from(io::Error::from(kind)) else {
                panic!("通信エラーが必要です");
            };
            assert_eq!(retryable_transport(&error), retryable);
        }
    }
}

fn status_error(status: u16, url: &Url) -> RemoteRegistryFetchError {
    RemoteRegistryFetchError {
        retryable: (500..=599).contains(&status),
        message: format!(
            "remote request failed: {} status={status}",
            display_url(url)
        ),
    }
}

fn display_url(url: &Url) -> Url {
    let mut display = url.clone();
    display.set_query(None);
    display.set_fragment(None);
    display
}

fn read_response_body(
    response: ureq::Response,
    url: &str,
) -> Result<Vec<u8>, RemoteRegistryFetchError> {
    let mut body = Vec::new();
    response
        .into_reader()
        .read_to_end(&mut body)
        .map_err(|error| RemoteRegistryFetchError {
            retryable: true,
            message: format!(
                "remote response の読み取りに失敗しました: {} ({})",
                Url::parse(url)
                    .ok()
                    .as_ref()
                    .map(display_url)
                    .map_or(String::new(), |url| url.to_string()),
                error.kind()
            ),
        })?;
    Ok(body)
}
