//! Updates execution arguments only.
use super::super::super::{fail, take_value};
use super::ExecutionArguments;
pub(super) fn parse(parsed: &mut ExecutionArguments, args: &[String], index: &mut usize) {
    let ExecutionArguments {
        engine,
        profile,
        profile_explicit,
        capabilities,
        environment,
        target_option,
        io_fixture,
        effects,
        ..
    } = parsed;
    match args[*index].as_str() {
        "--engine" => {
            *engine = take_value(args, index, "--engine").unwrap_or_else(|error| fail(error))
        }
        "--profile" => {
            *profile_explicit = true;
            *profile = take_value(args, index, "--profile").unwrap_or_else(|error| fail(error))
        }
        "--capability" => capabilities
            .push(take_value(args, index, "--capability").unwrap_or_else(|error| fail(error))),
        "--env" => {
            let value = take_value(args, index, "--env").unwrap_or_else(|error| fail(error));
            let (key, value) = value
                .split_once('=')
                .unwrap_or_else(|| fail("--env requires KEY=VALUE".into()));
            environment.insert(key.to_string(), value.to_string());
        }
        "--target" => {
            *target_option =
                Some(take_value(args, index, "--target").unwrap_or_else(|error| fail(error)))
        }
        "--io-fixture" => {
            if io_fixture.is_some() {
                fail("test.io.fixture_invalid: --io-fixture は1回だけ指定できます".into());
            }
            *io_fixture =
                Some(take_value(args, index, "--io-fixture").unwrap_or_else(|error| fail(error)));
        }
        "--experimental-effects" => effects.experimental = true,
        "--effect-stage" => {
            let value =
                take_value(args, index, "--effect-stage").unwrap_or_else(|error| fail(error));
            effects.stage = Some(
                value
                    .parse()
                    .unwrap_or_else(|error| fail(format!("test.effect_stage.invalid: {error}"))),
            );
        }
        _ => unreachable!("coordinator selects the argument owner"),
    }
}
