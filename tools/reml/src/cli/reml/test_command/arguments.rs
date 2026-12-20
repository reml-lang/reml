//! Defaults and consumption order for test arguments.
mod execution;
mod mode;
mod selection;
mod timing;
use super::super::{fail, BTreeMap};
pub(super) struct ModeArguments {
    pub(super) report: String,
    pub(super) list: bool,
    pub(super) update_snapshots: bool,
    pub(super) snapshot_name: Option<String>,
    pub(super) candidate: Option<String>,
    pub(super) compat_main: bool,
    pub(super) inputs: Vec<String>,
}
impl Default for ModeArguments {
    fn default() -> Self {
        Self {
            report: "human".to_string(),
            list: false,
            update_snapshots: false,
            snapshot_name: None,
            candidate: None,
            compat_main: false,
            inputs: Vec::new(),
        }
    }
}
#[derive(Default)]
pub(super) struct SelectionArguments {
    pub(super) filter: Option<String>,
    pub(super) exact_id: Option<String>,
    pub(super) failed_only: bool,
    pub(super) tags: Vec<String>,
    pub(super) allow_empty: bool,
    pub(super) include_ignored: bool,
    pub(super) shuffle: bool,
    pub(super) seed: u64,
    pub(super) shard: Option<(u32, u32)>,
}
pub(super) struct ExecutionArguments {
    pub(super) engine: String,
    pub(super) profile: String,
    pub(super) profile_explicit: bool,
    pub(super) capabilities: Vec<String>,
    pub(super) environment: BTreeMap<String, String>,
    pub(super) target_option: Option<String>,
    pub(super) io_fixture: Option<String>,
    pub(super) effects: reml_execution::testing::TestEffectOptions,
}
impl Default for ExecutionArguments {
    fn default() -> Self {
        Self {
            engine: "mir".to_string(),
            profile: "normal".to_string(),
            profile_explicit: false,
            capabilities: Vec::new(),
            environment: BTreeMap::new(),
            target_option: None,
            io_fixture: None,
            effects: Default::default(),
        }
    }
}
pub(super) struct TimingArguments {
    pub(super) retry: u32,
    pub(super) suite_timeout_ms: Option<u64>,
    pub(super) infrastructure_timeout_ms: u64,
    pub(super) cleanup_timeout_ms: u64,
}
impl Default for TimingArguments {
    fn default() -> Self {
        Self {
            retry: 0u32,
            suite_timeout_ms: None,
            infrastructure_timeout_ms: 120_000u64,
            cleanup_timeout_ms: 5_000u64,
        }
    }
}
#[derive(Default)]
pub(super) struct Arguments {
    pub(super) mode: ModeArguments,
    pub(super) selection: SelectionArguments,
    pub(super) execution: ExecutionArguments,
    pub(super) timing: TimingArguments,
}
impl Arguments {
    pub(super) fn parse(args: &[String]) -> Self {
        let mut parsed = Self::default();
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--list" => mode::parse(&mut parsed.mode, args, &mut index),
                "--id" => selection::parse(&mut parsed.selection, args, &mut index),
                "--failed" => selection::parse(&mut parsed.selection, args, &mut index),
                "--tag" => selection::parse(&mut parsed.selection, args, &mut index),
                "--allow-empty" => selection::parse(&mut parsed.selection, args, &mut index),
                "--ignored" => selection::parse(&mut parsed.selection, args, &mut index),
                "--shuffle" => selection::parse(&mut parsed.selection, args, &mut index),
                "--seed" => selection::parse(&mut parsed.selection, args, &mut index),
                "--shard" => selection::parse(&mut parsed.selection, args, &mut index),
                "--retry" => timing::parse(&mut parsed.timing, args, &mut index),
                "--suite-timeout-ms" => timing::parse(&mut parsed.timing, args, &mut index),
                "--infrastructure-timeout-ms" => {
                    timing::parse(&mut parsed.timing, args, &mut index)
                }
                "--cleanup-timeout-ms" => timing::parse(&mut parsed.timing, args, &mut index),
                "--report" => mode::parse(&mut parsed.mode, args, &mut index),
                "--filter" => selection::parse(&mut parsed.selection, args, &mut index),
                "--engine" => execution::parse(&mut parsed.execution, args, &mut index),
                "--profile" => execution::parse(&mut parsed.execution, args, &mut index),
                "--capability" => execution::parse(&mut parsed.execution, args, &mut index),
                "--env" => execution::parse(&mut parsed.execution, args, &mut index),
                "--target" => execution::parse(&mut parsed.execution, args, &mut index),
                "--io-fixture" => execution::parse(&mut parsed.execution, args, &mut index),
                "--experimental-effects" | "--effect-stage" => {
                    execution::parse(&mut parsed.execution, args, &mut index)
                }
                "--update-snapshots" | "--snapshot-name" | "--candidate" => {
                    mode::parse(&mut parsed.mode, args, &mut index)
                }
                "--compat-main" => mode::parse(&mut parsed.mode, args, &mut index),
                "--runtime" => mode::parse(&mut parsed.mode, args, &mut index),
                "--help" | "-h" => {
                    println!("usage: reml test [--list] [--id TEST_ID|--failed] [--filter TEXT] [--tag TAG] [--allow-empty] [--ignored] [--shuffle] [--seed N] [--shard INDEX/TOTAL] [--retry N] [--suite-timeout-ms N] [--infrastructure-timeout-ms N] [--cleanup-timeout-ms N] [--engine aot|llvm_jit|mir] [--profile normal|deterministic|debug|const] [--capability NAME] [--env KEY=VALUE] [--io-fixture PATH] [--experimental-effects] [--effect-stage STAGE] [--compat-main|--runtime smoke] [--report human|json|ndjson|junit] SOURCE ...");
                    println!("       reml test --update-snapshots --id TEST_ID --snapshot-name NAME --candidate FILE SOURCE");
                    println!("       reml test --apply-snapshot FILE --approve-digest SHA256");
                    std::process::exit(0);
                }
                value if value.starts_with('-') => fail(format!("test.option.unknown: {value}")),
                value => parsed.mode.inputs.push(value.to_string()),
            }
            index += 1;
        }
        parsed
    }
    pub(super) fn validate(&self) {
        use super::super::test_error;
        use reml_contracts::testing::summary::TestRunErrorStage::Setup;

        let engine = &self.execution.engine;
        let profile = &self.execution.profile;
        let report = &self.mode.report;
        let errors = test_error::Context {
            report,
            inputs: &self.mode.inputs,
            test_id: self.selection.exact_id.as_deref(),
            compat_main: self.mode.compat_main,
        };
        if !matches!(engine.as_str(), "aot" | "llvm_jit" | "cranelift_jit" | "mir") {
            errors.abort(Setup, "test.engine.invalid", engine);
        }
        if !matches!(
            profile.as_str(),
            "normal" | "deterministic" | "debug" | "const"
        ) {
            errors.abort(Setup, "test.profile.invalid", profile);
        }
        if !matches!(report.as_str(), "human" | "json" | "ndjson" | "junit") {
            fail(format!("test.report.unsupported: {report}"));
        }
        if self.mode.compat_main
            && (self.execution.effects.experimental || self.execution.effects.stage.is_some())
        {
            errors.abort(
                Setup,
                "test.compat_main.effects_unsupported",
                "効果の実験機能とStage指定には第一級テストが必要です",
            );
        }
        let fixture_engine = engine == "mir"
            || (engine == "aot" && cfg!(all(target_os = "macos", target_arch = "aarch64")));
        if self.execution.io_fixture.is_some()
            && (!fixture_engine
                || (self.execution.profile_explicit && profile != "deterministic")
                || self.mode.list
                || self.mode.compat_main)
        {
            errors.abort(
                Setup,
                "test.io.fixture_unsupported",
                "--io-fixture には対応エンジンの deterministic テスト実行が必要です",
            );
        }
    }
}
