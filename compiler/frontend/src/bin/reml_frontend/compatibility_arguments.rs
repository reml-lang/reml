//! 互換設定のCLI・環境変数を同じ規則で解析する。
use super::{host_settings::ManifestInputError, run_settings::RunSettings};
use reml_frontend::output::cli::OutputFormat;
use reml_runtime_core::config::{
    compat::CONFIG_COMPAT_ENV_FIELDS, compatibility_profile_for_stage,
    invalid_compatibility_option, CompatibilityLayer, CompatibilityProfile,
    ConfigCompatibilityOverrides, ConfigCompatibilitySource, ConfigFormat,
};

#[derive(Default)]
struct Inputs {
    format: Option<ConfigFormat>,
    profile: Option<(CompatibilityProfile, &'static str)>,
    overrides: ConfigCompatibilityOverrides,
    has_fields: bool,
}

impl Inputs {
    fn selected_format(&self) -> Option<ConfigFormat> {
        self.format
            .or_else(|| self.profile.map(|(profile, _)| profile.format()))
    }

    fn into_layer(
        self,
        format: ConfigFormat,
        stage: reml_runtime_core::stage::StageId,
    ) -> Option<CompatibilityLayer> {
        if let Some((profile, _)) = self
            .profile
            .filter(|(profile, _)| profile.format() == format)
        {
            return Some(CompatibilityLayer::with_profile(profile, self.overrides));
        }
        self.has_fields.then(|| {
            CompatibilityLayer::from_overrides(
                compatibility_profile_for_stage(format, stage),
                None,
                self.overrides,
            )
        })
    }

    fn validate_format(
        &self,
        error: impl Fn(&str, &str, &str) -> ManifestInputError,
    ) -> Result<(), ManifestInputError> {
        if let (Some(format), Some((profile, location))) = (self.format, self.profile) {
            if format != profile.format() {
                return Err(error(
                    "profile",
                    location,
                    "プロファイルに対応する形式が違います",
                ));
            }
        }
        Ok(())
    }
}

pub(super) fn apply(
    settings: &mut RunSettings,
    output: OutputFormat,
) -> Result<(), ManifestInputError> {
    let error = |source, key: &str, location: &str, detail: &str| {
        let mut diagnostic =
            invalid_compatibility_option(source, &[key], location, detail).into_json();
        diagnostic["stage"] = "manifest_effective".into();
        ManifestInputError { diagnostic, output }
    };
    let cli_error = |key: &str, location: &str, detail: &str| {
        error(ConfigCompatibilitySource::Cli, key, location, detail)
    };
    let env_error = |key: &str, location: &str, detail: &str| {
        error(ConfigCompatibilitySource::Env, key, location, detail)
    };
    let env_value = |name, key| match std::env::var(name) {
        Ok(value) => Ok(Some(value)),
        Err(std::env::VarError::NotPresent) => Ok(None),
        Err(std::env::VarError::NotUnicode(_)) => {
            Err(env_error(key, name, "UTF-8で指定してください"))
        }
    };
    let mut cli = Inputs::default();
    for (flag, value) in &settings.config_compat_arguments {
        match flag.as_str() {
            "--config-format" => {
                cli.format = Some(
                    value
                        .parse()
                        .map_err(|reason| cli_error("format", flag, reason))?,
                );
            }
            "--config-compat" => {
                let profile = value
                    .parse::<CompatibilityProfile>()
                    .map_err(|reason| cli_error("profile", flag, &reason.to_string()))?;
                cli.profile = Some((profile, "--config-compat"));
            }
            "--config-override" => {
                let (key, value) = value.split_once('=').ok_or_else(|| {
                    cli_error("compatibility", flag, "key=value で指定してください")
                })?;
                cli.overrides
                    .set(key, value)
                    .map_err(|reason| cli_error(key, flag, &reason))?;
                cli.has_fields = true;
            }
            _ => unreachable!("互換設定のオプション"),
        }
    }
    let mut env = Inputs::default();
    if let Some(value) = env_value("REML_CONFIG_FORMAT", "format")? {
        env.format = Some(
            value
                .parse()
                .map_err(|reason| env_error("format", "REML_CONFIG_FORMAT", reason))?,
        );
    }
    if let Some(value) = env_value("REML_CONFIG_COMPAT", "profile")? {
        let profile = value
            .parse::<CompatibilityProfile>()
            .map_err(|reason| env_error("profile", "REML_CONFIG_COMPAT", &reason.to_string()))?;
        env.profile = Some((profile, "REML_CONFIG_COMPAT"));
    }
    for &(name, key) in CONFIG_COMPAT_ENV_FIELDS {
        if let Some(value) = env_value(name, key)? {
            env.overrides
                .set(key, &value)
                .map_err(|reason| env_error(key, name, &reason))?;
            env.has_fields = true;
        }
    }
    cli.validate_format(cli_error)?;
    env.validate_format(env_error)?;
    let format = cli
        .selected_format()
        .or_else(|| env.selected_format())
        .unwrap_or(settings.config_format);
    let stage = settings.config_stage();
    settings.config_format = format;
    settings.config_compat_cli = cli.into_layer(format, stage);
    settings.config_compat_env = env.into_layer(format, stage);
    Ok(())
}
