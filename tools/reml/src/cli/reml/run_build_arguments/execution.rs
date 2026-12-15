//! Execution arguments and defaults.

use super::super::{fail, take_value};
use super::super::{parse_feature_requirement, parse_profile};
use reml_contracts::cli::BuildProfileId;
use reml_contracts::execution::{ExecutionFeatureRequirement, ExecutionProfileId};
use std::collections::BTreeMap;

pub(in super::super) struct ExecutionArguments {
    pub(in super::super) engine: Option<String>,
    pub(in super::super) execution_profile: Option<ExecutionProfileId>,
    pub(in super::super) build_profile: BuildProfileId,
    pub(in super::super) timeout_ms: Option<u64>,
    pub(in super::super) stage_timeout_ms: Option<u64>,
    pub(in super::super) environment: BTreeMap<String, String>,
    pub(in super::super) inherit_environment: bool,
    pub(in super::super) experimental_effects: bool,
    pub(in super::super) capabilities: Vec<String>,
    pub(in super::super) required_features: Vec<ExecutionFeatureRequirement>,
}

impl Default for ExecutionArguments {
    fn default() -> Self {
        Self {
            engine: None,
            execution_profile: None,
            build_profile: BuildProfileId::Dev,
            timeout_ms: Some(30_000),
            stage_timeout_ms: Some(120_000),
            environment: BTreeMap::new(),
            inherit_environment: false,
            experimental_effects: false,
            capabilities: Vec::new(),
            required_features: Vec::new(),
        }
    }
}

pub(super) fn parse(
    options: &mut ExecutionArguments,
    args: &[String],
    index: &mut usize,
    build_only: bool,
) {
    match args[*index].as_str() {
        "--engine" => {
            options.engine =
                Some(take_value(args, index, "--engine").unwrap_or_else(|error| fail(error)))
        }
        "--profile" => {
            let value = take_value(args, index, "--profile").unwrap_or_else(|error| fail(error));
            if build_only {
                options.build_profile = BuildProfileId::parse(&value)
                    .unwrap_or_else(|code| fail(format!("{code}: {value}")));
            } else {
                options.execution_profile =
                    Some(parse_profile(&value).unwrap_or_else(|error| fail(error)));
            }
        }
        "--timeout-ms" => {
            let value = take_value(args, index, "--timeout-ms").unwrap_or_else(|error| fail(error));
            options.timeout_ms = Some(
                value
                    .parse()
                    .unwrap_or_else(|_| fail("invalid --timeout-ms".into())),
            );
        }
        "--stage-timeout-ms" => {
            let value =
                take_value(args, index, "--stage-timeout-ms").unwrap_or_else(|error| fail(error));
            options.stage_timeout_ms = Some(
                value
                    .parse()
                    .unwrap_or_else(|_| fail("invalid --stage-timeout-ms".into())),
            );
        }
        "--env" => {
            let value = take_value(args, index, "--env").unwrap_or_else(|error| fail(error));
            let (key, value) = value
                .split_once('=')
                .unwrap_or_else(|| fail("--env requires KEY=VALUE".into()));
            options.environment.insert(key.into(), value.into());
        }
        "--inherit-env" => options.inherit_environment = true,
        "--experimental-effects" => options.experimental_effects = true,
        "--capability" => {
            options
                .capabilities
                .push(take_value(args, index, "--capability").unwrap_or_else(|error| fail(error)));
        }
        "--require-feature" => {
            let value =
                take_value(args, index, "--require-feature").unwrap_or_else(|error| fail(error));
            options
                .required_features
                .push(parse_feature_requirement(&value).unwrap_or_else(|error| fail(error)));
        }
        _ => unreachable!("run/build option routing"),
    }
}
