//! Applies CLI overrides to parser execution settings, borrowing only the settings and explicit-option state.
use super::run_settings::RunSettings;
use reml_frontend::diagnostic::filter::AuditPolicy;
use reml_frontend::diagnostic::filter::DiagnosticFilter;
use reml_frontend::lexer::IdentifierProfile;
use reml_frontend::parser::LeftRecursionMode;
use reml_runtime::text::LocaleId;
use std::str::FromStr;

#[derive(Default)]
pub(super) struct RunOverrides {
    pub(super) trace: bool,
    pub(super) merge_warnings: bool,
    pub(super) experimental_effects: bool,
    pub(super) diagnostic_filter: bool,
    pub(super) audit_policy: bool,
    pub(super) allow_top_level_expr: bool,
}

pub(super) fn parse_argument<I: Iterator<Item = String>>(
    flag: &str,
    args: &mut I,
    run_config: &mut RunSettings,
    overrides: &mut RunOverrides,
) -> Result<bool, Box<dyn std::error::Error>> {
    if apply_boolean(flag, run_config, overrides) {
        return Ok(true);
    }
    match flag {
        "--diagnostic-filter" => {
            let value = args
                .next()
                .ok_or("--diagnostic-filter は key=value 形式で指定してください")?;
            let existing = run_config.diagnostic_filter.take();
            let parsed = DiagnosticFilter::parse_assignment(existing, &value)?;
            run_config.diagnostic_filter = Some(parsed);
            overrides.diagnostic_filter = true;
        }
        "--audit-policy" => {
            let value = args
                .next()
                .ok_or("--audit-policy は key=value 形式で指定してください")?;
            let existing = run_config.audit_policy.take();
            let parsed = AuditPolicy::parse_assignment(existing, &value)?;
            run_config.audit_policy = Some(parsed);
            overrides.audit_policy = true;
        }
        "--left-recursion" => {
            let value = args
                .next()
                .ok_or("--left-recursion は値を伴う必要があります")?;
            run_config.left_recursion = LeftRecursionMode::from_str(&value)
                .map_err(|_| format!("--left-recursion の値 `{value}` は無効です"))?;
        }
        "--syntax-recovery" => {
            let value = args
                .next()
                .ok_or("--syntax-recovery は collect または fail-fast を指定してください")?;
            run_config.syntax_recovery = Some(
                value
                    .parse()
                    .map_err(|message| format!("--syntax-recovery `{value}`: {message}"))?,
            );
        }
        "--syntax-max-diagnostics" | "--syntax-max-recoveries" => {
            let number = args
                .next()
                .and_then(|value| value.parse::<usize>().ok())
                .ok_or_else(|| format!("{flag} は0以上の整数を指定してください"))?;
            let limit = if flag == "--syntax-max-diagnostics" {
                &mut run_config.syntax_limits.max_diagnostics
            } else {
                &mut run_config.syntax_limits.max_recoveries
            };
            *limit = Some(number);
        }
        "--lex-profile" => {
            let value = args
                .next()
                .ok_or("--lex-profile は ascii|unicode の値を伴う必要があります")?;
            run_config.lex_identifier_profile = value
                    .parse::<IdentifierProfile>()
                    .map_err(|_| {
                        format!(
                            "--lex-profile の値 `{value}` は `ascii` または `unicode` である必要があります"
                        )
                    })?;
        }
        "--lex-locale" => {
            let value = args
                .next()
                .ok_or("--lex-locale はロケール ID を伴う必要があります")?;
            match LocaleId::parse(&value) {
                Ok(locale) => run_config.lex_identifier_locale = Some(locale),
                Err(_) => eprintln!(
                    "[CLI] --lex-locale の値 `{value}` は無効なロケールなので無視されました"
                ),
            }
        }
        "--config-compat" | "--config-format" | "--config-override" => {
            let value = args
                .next()
                .ok_or_else(|| format!("{flag} は値を伴う必要があります"))?;
            run_config
                .config_compat_arguments
                .push((flag.to_owned(), value));
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn apply_boolean(flag: &str, run_config: &mut RunSettings, overrides: &mut RunOverrides) -> bool {
    match flag {
        "--packrat" => run_config.packrat = true,
        "--no-packrat" => run_config.packrat = false,
        "--trace" => {
            run_config.trace = true;
            overrides.trace = true;
        }
        "--no-trace" => {
            run_config.trace = false;
            overrides.trace = true;
        }
        "--merge-warnings" => {
            run_config.merge_warnings = true;
            overrides.merge_warnings = true;
        }
        "--no-merge-warnings" => {
            run_config.merge_warnings = false;
            overrides.merge_warnings = true;
        }
        "--allow-top-level-expr" => {
            run_config.allow_top_level_expr = true;
            overrides.allow_top_level_expr = true;
        }
        "--no-allow-top-level-expr" => {
            run_config.allow_top_level_expr = false;
            overrides.allow_top_level_expr = true;
        }
        "--require-eof" => run_config.require_eof = true,
        "--no-require-eof" => run_config.require_eof = false,
        "--legacy-result" => run_config.legacy_result = true,
        "--no-legacy-result" => run_config.legacy_result = false,
        "--experimental-effects" => {
            run_config.experimental_effects = true;
            overrides.experimental_effects = true;
        }
        "--no-experimental-effects" => {
            run_config.experimental_effects = false;
            overrides.experimental_effects = true;
        }
        "--ack-experimental-diagnostics" => {
            run_config.ack_experimental_diagnostics = true;
        }
        "--no-ack-experimental-diagnostics" => {
            run_config.ack_experimental_diagnostics = false;
        }
        _ => return false,
    }
    true
}
