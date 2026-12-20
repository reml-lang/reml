use super::arguments::UnicodeSelection;
use reml_contracts::{cli::CanonicalTarget, execution::ExecutionEngineId};
use reml_execution::project::{self, locale::LockedLocalePackage};
use reml_execution::{compile_run, inspection::read_pcre2_version};
use serde::Serialize;

#[derive(Serialize)]
pub(super) struct UnicodeReport {
    engine: ExecutionEngineId,
    target: CanonicalTarget,
    #[serde(skip_serializing_if = "Option::is_none")]
    jit_driver: Option<&'static str>,
    components: Vec<Component>,
}

#[derive(Serialize)]
struct Component {
    name: &'static str,
    implementation: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    implementation_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    package: Option<PackageVersion>,
    data_version: Option<String>,
    policy: &'static str,
    availability: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    inspection_error: Option<String>,
}

#[derive(Serialize)]
struct PackageVersion {
    name: &'static str,
    version: String,
}

pub(super) fn report(selection: UnicodeSelection) -> Result<UnicodeReport, String> {
    let locale = locked_locale(&selection)?;
    let [grapheme, normalization, case, width, regex] = reml_interpreter::unicode_data_versions();
    let native = selection.target == CanonicalTarget::Native;
    let regex_provider = "regex-syntax 0.8.8";
    let components = [
        (
            "grapheme_segmentation",
            "unicode-segmentation 1.12.0",
            grapheme,
            "UAX #29 拡張書記素クラスタ",
        ),
        (
            "normalization",
            "unicode-normalization 0.1.25",
            normalization,
            "NFC / NFD / NFKC / NFKD",
        ),
        (
            "case_mapping",
            "Reml の UCD 変換表",
            case.clone(),
            "Unicode 大文字・小文字変換",
        ),
        (
            "case_folding",
            "Reml の UCD 変換表",
            case,
            "完全な Default Case Folding（C / F）",
        ),
        (
            "terminal_display_width",
            "unicode-width 0.1.14",
            width,
            "曖昧な表示幅は1列",
        ),
        (
            "regex_classes",
            regex_provider,
            regex.clone(),
            "標準ライブラリの正規表現文字クラス",
        ),
    ];
    let mut components = components
        .into_iter()
        .map(|(name, provider, version, policy)| Component {
            name,
            implementation: native.then_some(provider),
            implementation_version: None,
            package: None,
            data_version: native.then_some(version),
            policy,
            availability: if native { "bundled" } else { "unsupported" },
            inspection_error: None,
        })
        .collect::<Vec<_>>();
    components.push(match (native, selection.engine) {
        (true, ExecutionEngineId::Mir) => Component {
            name: "match_regex",
            implementation: Some(regex_provider),
            implementation_version: None,
            package: None,
            data_version: Some(regex),
            policy: "文字列・バイト列の全体一致。既定はバイト単位",
            availability: "bundled",
            inspection_error: None,
        },
        (true, engine) => native_match_regex(engine),
        (false, _) => Component {
            name: "match_regex",
            implementation: None,
            implementation_version: None,
            package: None,
            data_version: None,
            policy: "文字列・バイト列の全体一致",
            availability: "unsupported",
            inspection_error: None,
        },
    });
    if let Some(locale) = locale {
        components.push(official_locale_component(&locale, native, selection.engine));
    }
    Ok(UnicodeReport {
        engine: selection.engine,
        target: selection.target,
        jit_driver: (selection.engine == ExecutionEngineId::LlvmJit).then_some("orc"),
        components,
    })
}

fn locked_locale(selection: &UnicodeSelection) -> Result<Option<LockedLocalePackage>, String> {
    let root = match &selection.project {
        Some(path) => project::discover_project_root(path)?,
        None => {
            let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
            match project::discover_project_root(&cwd) {
                Ok(root) if root.join("reml.lock").is_file() => root,
                _ => return Ok(None),
            }
        }
    };
    Ok(project::load_project_build_context(&root)?.official_locale)
}

fn official_locale_component(
    locale: &LockedLocalePackage,
    native: bool,
    engine: ExecutionEngineId,
) -> Component {
    let mut component = Component {
        name: "official_locale",
        implementation: None,
        implementation_version: None,
        package: Some(PackageVersion {
            name: project::locale::PACKAGE_ID,
            version: locale.version().to_owned(),
        }),
        data_version: None,
        policy: "固定のロケールデータを使う照合・複数形判定・メッセージ整形",
        availability: "unsupported",
        inspection_error: None,
    };
    if native && engine == ExecutionEngineId::Aot {
        component.implementation = Some("ICU4X compiled data");
        match compile_run::official_locale_data_version() {
            Ok(version) => {
                component.data_version = Some(version);
                component.availability = "bundled";
            }
            Err(error) => {
                component.availability = "unavailable";
                component.inspection_error = Some(error);
            }
        }
    }
    component
}

fn native_match_regex(engine: ExecutionEngineId) -> Component {
    let versions = if engine == ExecutionEngineId::Aot {
        compile_run::pcre2_version()
    } else {
        std::env::current_exe()
            .map_err(|error| format!("ORC実行器の配置を確認できません。{error}"))
            .and_then(|path| {
                let executor = path
                    .with_file_name(format!("reml_orc_executor{}", std::env::consts::EXE_SUFFIX));
                read_pcre2_version(&executor, &["--pcre2-version".into()], "ORCのPCRE2照会")
            })
    };
    let mut component = Component {
        name: "match_regex",
        implementation: Some("PCRE2"),
        implementation_version: None,
        package: None,
        data_version: None,
        policy: "文字列・バイト列の全体一致。既定はバイト単位",
        availability: "external",
        inspection_error: None,
    };
    match versions {
        Ok(versions) => {
            component.implementation_version = Some(versions.library);
            component.data_version = versions.unicode;
            if component.data_version.is_none() {
                component.availability = "external_no_unicode";
            }
        }
        Err(error) => component.inspection_error = Some(error),
    }
    component
}

impl UnicodeReport {
    pub(super) fn print(&self) {
        let engine = match self.engine {
            ExecutionEngineId::Aot => "aot",
            ExecutionEngineId::LlvmJit => "llvm_jit / orc",
            ExecutionEngineId::CraneliftJit => "cranelift_jit",
            ExecutionEngineId::Mir => "mir",
        };
        println!("Unicode データ ({engine}, {})", self.target.as_str());
        for component in &self.components {
            let version =
                component
                    .data_version
                    .as_deref()
                    .unwrap_or(match component.availability {
                        "external" | "unavailable" => "版を取得できません",
                        "external_no_unicode" => "Unicodeサポートなし",
                        _ => "未対応",
                    });
            let provider = component.implementation.unwrap_or("―");
            let mut provider = match &component.implementation_version {
                Some(version) => format!("{provider} {version}"),
                None => provider.into(),
            };
            if let Some(package) = &component.package {
                provider = format!("{}@{}  {provider}", package.name, package.version);
            }
            println!(
                "  {}  {version}  {provider}  {}",
                component.name, component.policy
            );
            if let Some(error) = &component.inspection_error {
                println!("    {error}");
            }
        }
    }
}
