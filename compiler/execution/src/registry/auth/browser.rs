use super::{exchange, is_loopback, request_json, Credential, Exchange};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
use url::Url;

#[derive(Deserialize)]
struct Settings {
    schema: String,
    authorization_endpoint: String,
    client_id: String,
}

pub fn authenticate(registry: &Url, no_open: bool, local_test: bool) -> Result<Credential, String> {
    let settings: Settings =
        serde_json::from_slice(&request_json(registry, "auth/oidc", None, None)?)
            .map_err(|_| "registry.auth.oidc_settings_invalid")?;
    let mut authorization = Url::parse(&settings.authorization_endpoint)
        .map_err(|_| "registry.auth.oidc_settings_invalid")?;
    if settings.schema != "reml.registry-oidc/1"
        || settings.client_id.is_empty()
        || authorization.host().is_none()
        || !authorization.username().is_empty()
        || authorization.password().is_some()
        || authorization.fragment().is_some()
        || authorization.query().is_some()
        || !(authorization.scheme() == "https" || local_test && is_loopback(&authorization))
    {
        return Err("registry.auth.oidc_settings_invalid".into());
    }
    let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .map_err(|_| "registry.auth.callback_unavailable")?;
    let redirect = format!(
        "http://{}/callback",
        listener
            .local_addr()
            .map_err(|_| "registry.auth.callback_unavailable")?
    );
    let state = challenge()?;
    let nonce = challenge()?;
    let verifier = challenge()?;
    let digest = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    authorization
        .query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("scope", "openid")
        .append_pair("client_id", &settings.client_id)
        .append_pair("redirect_uri", &redirect)
        .append_pair("state", &state)
        .append_pair("nonce", &nonce)
        .append_pair("code_challenge_method", "S256")
        .append_pair("code_challenge", &digest);
    if no_open {
        println!("{authorization}");
        std::io::stdout()
            .flush()
            .map_err(|_| "registry.auth.output_failed")?;
    } else {
        open_browser(&authorization)?;
    }
    let code = authorization_code(listener, &state)?;
    exchange(
        registry,
        Exchange::Oidc {
            code: &code,
            code_verifier: &verifier,
            redirect_uri: &redirect,
            nonce: &nonce,
        },
        None,
    )
}

fn challenge() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| "registry.auth.random_unavailable")?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn open_browser(url: &Url) -> Result<(), String> {
    let mut command = if cfg!(target_os = "macos") {
        Command::new("open")
    } else if cfg!(windows) {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    let status = command
        .arg(url.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|_| "registry.auth.browser_unavailable")?;
    if !status.success() {
        return Err("registry.auth.browser_unavailable".into());
    }
    Ok(())
}

fn authorization_code(listener: TcpListener, state: &str) -> Result<String, String> {
    listener
        .set_nonblocking(true)
        .map_err(|_| "registry.auth.callback_unavailable")?;
    let deadline = Instant::now() + Duration::from_secs(180);
    while Instant::now() < deadline {
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
                continue;
            }
            Err(_) => return Err("registry.auth.callback_unavailable".into()),
        };
        if stream.set_nonblocking(false).is_err()
            || stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .is_err()
            || stream
                .set_write_timeout(Some(Duration::from_secs(2)))
                .is_err()
        {
            continue;
        }
        let result = read_code(&mut stream, state);
        let (status, text) = if result.as_ref().is_some_and(Result::is_ok) {
            (
                "200 OK",
                "認証応答を受け取りました。Reml CLIに戻ってください。",
            )
        } else {
            ("400 Bad Request", "認証応答を確認できませんでした。")
        };
        let _ = write!(stream, "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
        if let Some(result) = result {
            return result;
        }
    }
    Err("registry.auth.callback_timeout".into())
}

fn read_code(stream: &mut TcpStream, expected_state: &str) -> Option<Result<String, String>> {
    let mut reader = BufReader::new(stream.take(8192));
    let mut first = String::new();
    reader.read_line(&mut first).ok()?;
    let mut parts = first.split_whitespace();
    if parts.next()? != "GET" {
        return None;
    }
    let (path, query) = parts.next()?.split_once('?')?;
    if path != "/callback" {
        return None;
    }
    let mut parameters = std::collections::BTreeMap::new();
    for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
        if parameters.insert(key, value).is_some() {
            return None;
        }
    }
    if parameters.get("state")?.as_ref() != expected_state {
        return None;
    }
    if parameters.contains_key("error") {
        return Some(Err("registry.auth.denied".into()));
    }
    let code = parameters.get("code")?;
    (!code.is_empty()).then(|| Ok(code.to_string()))
}
