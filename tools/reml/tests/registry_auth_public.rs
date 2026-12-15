use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Command, Output, Stdio},
    thread,
    time::{Duration, Instant, SystemTime},
};
use url::Url;

const CLI: &str = env!("CARGO_BIN_EXE_reml");

struct Request {
    line: String,
    headers: BTreeMap<String, String>,
    body: Value,
}

fn receive(listener: &TcpListener) -> (TcpStream, Request) {
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    let stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("試験用レジストリに接続がありませんでした {error}"),
        }
    };
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let mut headers = BTreeMap::new();
    loop {
        let mut header = String::new();
        assert_ne!(reader.read_line(&mut header).unwrap(), 0);
        if header.trim().is_empty() {
            break;
        }
        let (name, value) = header.split_once(':').unwrap();
        headers.insert(name.to_ascii_lowercase(), value.trim().to_owned());
    }
    let length = headers
        .get("content-length")
        .map_or(0, |length| length.parse().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let body = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap()
    };
    (
        reader.into_inner(),
        Request {
            line,
            headers,
            body,
        },
    )
}

fn respond(mut stream: TcpStream, status: &str, body: Value) {
    let body = body.to_string();
    write!(stream, "HTTP/1.0 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
}

fn audit(root: &Path) -> (String, Vec<Value>) {
    let raw = fs::read_to_string(root.join("registry-audit.ndjson")).unwrap();
    let events = raw
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (raw, events)
}

fn read_callback(mut redirect: Url, state: &str) -> u16 {
    redirect
        .query_pairs_mut()
        .append_pair("state", state)
        .append_pair("code", "authorization-code-fixture");
    match ureq::get(redirect.as_str()).call() {
        Ok(response) | Err(ureq::Error::Status(_, response)) => response.status(),
        Err(error) => panic!("コールバックに接続できませんでした {error}"),
    }
}

fn start() -> (tempfile::TempDir, TcpListener, String) {
    let root = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let destination = format!("http://{}/registry", listener.local_addr().unwrap());
    (root, listener, destination)
}

fn expires_in(seconds: u64) -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + seconds
}

fn visible(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn workflow_assertion(signing: &SigningKey, registry: &str, workflow: &str) -> String {
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"EdDSA","typ":"JWT"}"#);
    let claims = URL_SAFE_NO_PAD.encode(
        json!({"iss":"https://ci.fixture.invalid", "aud":registry, "sub":workflow, "exp":expires_in(300)}).to_string(),
    );
    let message = format!("{header}.{claims}");
    let signature = URL_SAFE_NO_PAD.encode(signing.sign(message.as_bytes()).to_bytes());
    format!("{message}.{signature}")
}

fn registered_workflow(header: &str, key: &VerifyingKey, registry: &str) -> bool {
    let assertion = header.strip_prefix("Bearer ").unwrap();
    let (message, signature) = assertion.rsplit_once('.').unwrap();
    let signature = Signature::from_slice(&URL_SAFE_NO_PAD.decode(signature).unwrap()).unwrap();
    key.verify_strict(message.as_bytes(), &signature).unwrap();
    let (_, claims) = message.split_once('.').unwrap();
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap();
    assert_eq!(claims["iss"], "https://ci.fixture.invalid");
    assert_eq!(claims["aud"], registry);
    assert!(claims["exp"].as_u64().unwrap() > expires_in(0));
    claims["sub"] == "registered-workflow"
}

#[test]
fn browser_login_checks_callback_and_uses_scoped_session() {
    let (root, listener, destination) = start();
    let audit_path = root.path().join("index-audit.ndjson");
    let mut child = Command::new(CLI)
        .args([
            "registry",
            "login",
            &destination,
            "--local-test",
            "--no-open",
            "--network-capability",
            "--",
        ])
        .args([
            CLI,
            "registry",
            "list",
            "--network-capability",
            "--registry",
            &destination,
            "--audit-log",
        ])
        .arg(&audit_path)
        .env("REML_CONFIG_DIR", root.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut target = String::new();
    output.read_line(&mut target).unwrap();
    assert_eq!(target.trim(), format!("ログイン先 {destination}"));
    let (stream, request) = receive(&listener);
    assert!(request.line.starts_with("GET /registry/auth/oidc "));
    respond(
        stream,
        "200 OK",
        json!({"schema":"reml.registry-oidc/1", "authorization_endpoint":format!("{destination}/authorize"), "client_id":"reml-fixture"}),
    );
    let mut url = String::new();
    output.read_line(&mut url).unwrap();
    let authorization = Url::parse(url.trim()).unwrap();
    let parameters: BTreeMap<_, _> = authorization.query_pairs().into_owned().collect();
    assert_eq!(parameters["client_id"], "reml-fixture");
    assert_eq!(parameters["scope"], "openid");
    assert_eq!(parameters["code_challenge_method"], "S256");
    let redirect = Url::parse(&parameters["redirect_uri"]).unwrap();
    assert_eq!(read_callback(redirect.clone(), "wrong-state"), 400);
    assert_eq!(read_callback(redirect, &parameters["state"]), 200);
    let (stream, request) = receive(&listener);
    assert!(request.line.starts_with("POST /registry/auth/session "));
    assert_eq!(request.body["method"], "oidc");
    assert_eq!(request.body["code"], "authorization-code-fixture");
    assert_eq!(request.body["nonce"], parameters["nonce"]);
    assert_eq!(request.body["redirect_uri"], parameters["redirect_uri"]);
    let verifier = request.body["code_verifier"].as_str().unwrap();
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        parameters["code_challenge"]
    );
    respond(
        stream,
        "200 OK",
        json!({"access_token":"browser-session-fixture", "expires_at_unix":expires_in(300)}),
    );
    let (stream, request) = receive(&listener);
    assert!(request.line.starts_with("GET /registry "));
    assert_eq!(
        request.headers["authorization"],
        "Bearer browser-session-fixture"
    );
    respond(stream, "200 OK", json!({"fixture":true}));
    let mut tail = String::new();
    output.read_to_string(&mut tail).unwrap();
    let result = child.wait_with_output().unwrap();
    assert!(result.status.success(), "{}", visible(&result));
    assert!(tail.contains("\"fixture\": true"));
    let (raw, events) = audit(root.path());
    assert_eq!(events[0]["method"], "oidc");
    assert_eq!(events[0]["subject"], destination);
    assert_eq!(events[0]["result"], "authenticated");
    assert!(!format!("{target}{url}{tail}{}{raw}", visible(&result))
        .contains("browser-session-fixture"));
    assert!(!raw.contains("authorization-code-fixture"));
}

#[test]
fn ci_exchange_checks_registration_and_expiry_and_pat_rebinding_requires_login() {
    let (root, listener, destination) = start();
    let other = format!("{destination}-other");
    let different_config = root.path().join("rebound.toml");
    fs::write(
        root.path().join("registries.toml"),
        format!("[registries]\nfixture = '{destination}'\n"),
    )
    .unwrap();
    fs::write(
        &different_config,
        format!("[registries]\nfixture = '{other}'\n"),
    )
    .unwrap();
    let signing = SigningKey::from_bytes(&[21; 32]);
    let registered = workflow_assertion(&signing, &destination, "registered-workflow");
    let unregistered = workflow_assertion(&signing, &destination, "unregistered-workflow");
    let verifying = signing.verifying_key();
    let registry = destination.clone();
    let server = thread::spawn(move || {
        for lifetime in [None, Some(1800), Some(300)] {
            let (stream, request) = receive(&listener);
            assert_eq!(request.body["method"], "ci_oidc");
            assert_eq!(
                registered_workflow(&request.headers["authorization"], &verifying, &registry),
                lifetime.is_some()
            );
            if let Some(lifetime) = lifetime {
                respond(
                    stream,
                    "200 OK",
                    json!({"access_token":"ci-session-fixture", "expires_at_unix":expires_in(lifetime)}),
                );
            } else {
                respond(
                    stream,
                    "403 Forbidden",
                    json!({"error":"unauthorized workflow"}),
                );
            }
        }
        let (stream, request) = receive(&listener);
        assert!(request.line.starts_with("GET /registry "));
        assert_eq!(
            request.headers["authorization"],
            "Bearer ci-session-fixture"
        );
        respond(stream, "200 OK", json!({"ci":true}));

        let (stream, request) = receive(&listener);
        assert_eq!(request.body["method"], "pat");
        assert_eq!(
            request.headers["authorization"],
            "Bearer pat-fixture-secret"
        );
        respond(
            stream,
            "200 OK",
            json!({"access_token":"pat-session-fixture", "expires_at_unix":expires_in(300)}),
        );
        let (stream, request) = receive(&listener);
        assert!(request.line.starts_with("GET /registry-other "));
        assert!(!request.headers.contains_key("authorization"));
        respond(
            stream,
            "401 Unauthorized",
            json!({"error":"login required"}),
        );
    });
    let invoke = |method: &[&str], variable: &str, value: &str, config: Option<&Path>| {
        let mut command = Command::new(CLI);
        command
            .args([
                "registry",
                "login",
                "fixture",
                "--local-test",
                "--network-capability",
            ])
            .args(method)
            .args([
                "--",
                CLI,
                "registry",
                "list",
                "--registry",
                "fixture",
                "--network-capability",
                "--audit-log",
            ])
            .arg(root.path().join("index-audit.ndjson"))
            .env("REML_CONFIG_DIR", root.path())
            .env(variable, value);
        if let Some(path) = config {
            command.arg("--config").arg(path);
        }
        command.output().unwrap()
    };
    let rejected = invoke(&["--ci"], "REML_CI_OIDC_TOKEN", &unregistered, None);
    assert!(visible(&rejected).contains("registry.auth.denied"));
    let too_long = invoke(&["--ci"], "REML_CI_OIDC_TOKEN", &registered, None);
    assert!(visible(&too_long).contains("registry.auth.expiry_invalid"));
    let ci = invoke(&["--ci"], "REML_CI_OIDC_TOKEN", &registered, None);
    assert!(ci.status.success(), "{}", visible(&ci));
    let rebound = invoke(
        &["--pat", "--token-env", "FIXTURE_PAT", "--save"],
        "FIXTURE_PAT",
        "pat-fixture-secret",
        Some(&different_config),
    );
    assert!(!rebound.status.success());
    assert!(visible(&rebound).contains("資格情報保管庫を利用できません"));
    assert!(visible(&rebound).contains("registry.auth.login_required"));
    server.join().unwrap();
    let (raw, events) = audit(root.path());
    assert_eq!(
        events
            .iter()
            .map(|event| event["result"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["failed", "failed", "authenticated", "authenticated"]
    );
    assert_eq!(events[3]["method"], "pat");
    assert_eq!(events[3]["subject"], destination);
    for secret in [
        &registered,
        &unregistered,
        "ci-session-fixture",
        "pat-fixture-secret",
        "pat-session-fixture",
    ] {
        assert!(!format!("{}{raw}", visible(&ci)).contains(secret));
        assert!(!visible(&rebound).contains(secret));
    }
}

#[test]
fn audit_failure_preserves_previous_fixture_login_and_bypass_is_local_only() {
    let root = tempfile::tempdir().unwrap();
    let store = root.path().join("credentials.json");
    let invoke = |token: &str, extra: &[&str]| {
        Command::new(CLI)
            .args([
                "registry",
                "login",
                "http://127.0.0.1:18725/fixture",
                "--token",
                token,
                "--credential-store",
            ])
            .arg(&store)
            .args(extra)
            .env("REML_CONFIG_DIR", root.path())
            .output()
            .unwrap()
    };
    let first = invoke("first-fixture-token", &["--local-test"]);
    assert!(first.status.success(), "{}", visible(&first));
    let original = fs::read(&store).unwrap();
    let failed = invoke(
        "candidate-fixture-token",
        &["--local-test", "--audit-log", root.path().to_str().unwrap()],
    );
    assert!(!failed.status.success());
    assert!(visible(&failed).contains("registry.auth.audit_write_failed"));
    assert_eq!(fs::read(&store).unwrap(), original);
    let denied = invoke("candidate-fixture-token", &["--allow-missing-audit"]);
    assert!(!denied.status.success());
    assert_eq!(fs::read(&store).unwrap(), original);
    let bypass = invoke(
        "candidate-fixture-token",
        &["--local-test", "--allow-missing-audit"],
    );
    assert!(bypass.status.success(), "{}", visible(&bypass));
    let updated: Value = serde_json::from_slice(&fs::read(&store).unwrap()).unwrap();
    assert_eq!(updated["token"], "candidate-fixture-token");
    let (raw, events) = audit(root.path());
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["subject"], "http://127.0.0.1:18725/fixture");
    assert!(!raw.contains("fixture-token"));
    assert!(!visible(&failed).contains("fixture-token"));
}
