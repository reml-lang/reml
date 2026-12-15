//! 認証結果を監査に記録してから、利用者が選んだ保存先で資格情報を有効にする。

use super::super::{command_failed, fail, registry_audit, take_value};
use reml_execution::registry::{
    auth::{self, Credential, Exchange},
    store_token,
};
use std::{
    env,
    io::{IsTerminal, Write},
    path::{Path, PathBuf},
    process::Command,
};
use url::Url;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Method {
    #[default]
    Oidc,
    CiOidc,
    Pat,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Oidc => "oidc",
            Self::CiOidc => "ci_oidc",
            Self::Pat => "pat",
        }
    }
}

#[derive(Default)]
struct Options<'a> {
    alias: Option<&'a str>,
    registry: Option<String>,
    config: Option<PathBuf>,
    audit_log: Option<PathBuf>,
    local_test: bool,
    allow_missing_audit: bool,
    network_capability: bool,
    method: Method,
    secret_env: Option<String>,
    fixture_storage: Option<PathBuf>,
    fixture_token: Option<String>,
    save: bool,
    no_open: bool,
    session_command: &'a [String],
}

impl<'a> Options<'a> {
    fn parse(args: &'a [String]) -> Self {
        let mut options = Self::default();
        let mut index = 0;
        while index < args.len() {
            let flag = args[index].as_str();
            let mut value =
                || take_value(args, &mut index, flag).unwrap_or_else(|error| fail(error));
            match flag {
                "--" => {
                    options.session_command = &args[index + 1..];
                    if options.session_command.is_empty() {
                        fail("registry.auth.session_command_missing".into());
                    }
                    break;
                }
                "--help" | "-h" => {
                    println!("reml registry login <alias|URL> [--registry URL] [--config PATH] [--network-capability] [--pat|--ci] [--token-env NAME] [--save] [--no-open] [--audit-log PATH] [-- COMMAND ...]");
                    std::process::exit(0);
                }
                "--registry" => options.registry = Some(value()),
                "--config" => options.config = Some(value().into()),
                "--audit-log" => options.audit_log = Some(value().into()),
                "--token-env" => options.secret_env = Some(value()),
                "--credential-store" => options.fixture_storage = Some(value().into()),
                "--token" => options.fixture_token = Some(value()),
                "--local-test" => options.local_test = true,
                "--allow-missing-audit" => options.allow_missing_audit = true,
                "--network-capability" => options.network_capability = true,
                "--save" => options.save = true,
                "--no-open" => options.no_open = true,
                "--pat" if options.method == Method::Oidc => options.method = Method::Pat,
                "--ci" if options.method == Method::Oidc => options.method = Method::CiOidc,
                value if !value.starts_with('-') && options.alias.is_none() => {
                    options.alias = Some(value);
                }
                _ => fail("registry.auth.option_invalid".into()),
            }
            index += 1;
        }
        options
    }

    fn authenticate(&self, url: &Url) -> Result<Credential, String> {
        match self.method {
            Method::Oidc => auth::authenticate(url, self.no_open, self.local_test),
            Method::CiOidc => {
                let secret = env::var(self.secret_env.as_deref().unwrap_or("REML_CI_OIDC_TOKEN"))
                    .map_err(|_| "registry.auth.oidc_assertion_missing")?;
                auth::exchange(url, Exchange::CiOidc, Some(&secret))
            }
            Method::Pat => {
                let secret = if let Some(name) = &self.secret_env {
                    env::var(name).map_err(|_| "registry.auth.pat_missing")?
                } else {
                    rpassword::prompt_password("レジストリのPATを入力してください。 ")
                        .map_err(|_| "registry.auth.pat_input_unavailable")?
                };
                auth::exchange(url, Exchange::Pat, Some(&secret))
            }
        }
    }
}

pub(super) fn run(args: &[String]) -> ! {
    let options = Options::parse(args);
    let is_fixture = options.fixture_storage.is_some() || options.fixture_token.is_some();
    if (!options.local_test && (is_fixture || options.allow_missing_audit))
        || (options.save && options.method == Method::CiOidc)
        || (options.no_open && options.method != Method::Oidc)
        || (options.secret_env.is_some() && options.method == Method::Oidc)
    {
        fail("registry.auth.mode_invalid".into());
    }
    let configured = options
        .registry
        .as_deref()
        .or(options.alias)
        .unwrap_or_else(|| fail("registry.url.missing".into()));
    let url = auth::destination(configured, options.config.as_deref())
        .unwrap_or_else(|error| command_failed(error));
    if options.local_test != auth::is_loopback(&url) {
        fail("registry.auth.local_test_requires_loopback".into());
    }
    let label = url.as_str();
    let audit = options.audit_log.clone().or_else(|| {
        if options.allow_missing_audit {
            None
        } else {
            auth::user_config_path("registry-audit.ndjson")
        }
    });
    if audit.is_none() && !options.allow_missing_audit {
        command_failed("registry.auth.audit_unavailable".into());
    }
    println!("ログイン先 {label}");
    std::io::stdout()
        .flush()
        .unwrap_or_else(|_| command_failed("registry.auth.output_failed".into()));

    if is_fixture {
        if options.save || !options.session_command.is_empty() || options.secret_env.is_some() {
            fail("registry.auth.mode_invalid".into());
        }
        let token = options
            .fixture_token
            .as_deref()
            .filter(|token| auth::valid_secret(token))
            .unwrap_or_else(|| fail("registry.auth.missing".into()));
        let path = options
            .fixture_storage
            .as_deref()
            .unwrap_or_else(|| fail("registry.credential_store.missing".into()));
        record(audit.as_deref(), label, "pat", "authenticated");
        store_token(path, label, token).unwrap_or_else(|error| command_failed(error));
        println!("試験用の資格情報を保存しました");
        std::process::exit(0);
    }
    if !options.network_capability {
        command_failed("registry.network.capability_required".into());
    }
    let credential = match options.authenticate(&url) {
        Ok(credential) => credential,
        Err(error) => {
            record(audit.as_deref(), label, options.method.name(), "failed");
            command_failed(error);
        }
    };
    record(
        audit.as_deref(),
        label,
        options.method.name(),
        "authenticated",
    );
    if options.save {
        if !options.local_test && auth::save(&url, &credential).is_ok() {
            println!("OSの資格情報保管庫に保存しました");
            if options.session_command.is_empty() {
                std::process::exit(0);
            }
        } else {
            eprintln!("OSの資格情報保管庫を利用できません。資格情報はセッション内で使えます。");
        }
    }
    let mut command = if let Some((program, arguments)) = options.session_command.split_first() {
        let mut command = Command::new(program);
        command.args(arguments);
        command
    } else if std::io::stdin().is_terminal() && options.method != Method::CiOidc {
        let program =
            env::var_os(if cfg!(windows) { "COMSPEC" } else { "SHELL" }).unwrap_or_else(|| {
                if cfg!(windows) {
                    "cmd.exe".into()
                } else {
                    "/bin/sh".into()
                }
            });
        println!("このシェルを終了するとセッションが終了します");
        Command::new(program)
    } else {
        command_failed(
            "registry.auth.session_command_required: -- の後に実行するコマンドを指定してください"
                .into(),
        );
    };
    command.env_remove("REML_CI_OIDC_TOKEN");
    if let Some(name) = &options.secret_env {
        command.env_remove(name);
    }
    credential.command_environment(&mut command, &url);
    let status = command
        .status()
        .unwrap_or_else(|_| command_failed("registry.auth.session_failed".into()));
    std::process::exit(status.code().unwrap_or(1));
}

fn record(path: Option<&Path>, url: &str, method: &str, result: &str) {
    if let Some(path) = path {
        registry_audit::record_login(path, url, method, result)
            .unwrap_or_else(|error| command_failed(error));
    }
}
