//! Controls measurement order and owns the exchange, executable, oracle, samples, report, and encoded bytes.
mod arguments;
mod control;
mod output;
mod samples;
use super::fail;
use reml_contracts::measurement::{aggregate_measurement, MeasurementOracle, MeasurementStatus};

pub(super) fn run(args: &[String]) -> ! {
    let arguments::Arguments {
        control:
            control::Controls {
                scenario,
                warmup_count,
                sample_count,
                expected_exit_status,
                expected_stdout_sha256,
                report_path,
            },
        run_args,
    } = arguments::parse(args);
    let exchange = tempfile::tempdir()
        .unwrap_or_else(|error| fail(format!("measurement.exchange.unavailable: {error}")));
    let executable = std::env::current_exe()
        .unwrap_or_else(|error| fail(format!("measurement.executable.unavailable: {error}")));
    let oracle = MeasurementOracle {
        expected_exit_status,
        expected_stdout_sha256,
    };
    let samples = samples::collect(
        run_args,
        warmup_count,
        sample_count,
        &oracle,
        exchange.path(),
        &executable,
    );
    let report = aggregate_measurement(scenario, warmup_count, sample_count, oracle, samples);
    let encoded = output::encode(&report);
    output::emit(&encoded, report_path);
    std::process::exit(if report.status == MeasurementStatus::Pass {
        0
    } else {
        1
    });
}
