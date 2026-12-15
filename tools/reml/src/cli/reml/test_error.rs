//! 集約レポートを生成できない段階の診断を公開する。

use super::fail;
use reml_contracts::testing::{
    summary::{
        test_run_error_document, TestExecutionMode, TestRunDiagnostic, TestRunError,
        TestRunErrorStage,
    },
    TestSelectionCountsV2,
};
use reml_execution::testing::TestDiscoveryError;

pub(super) struct Context<'a> {
    pub(super) report: &'a str,
    pub(super) inputs: &'a [String],
    pub(super) test_id: Option<&'a str>,
    pub(super) compat_main: bool,
}

impl Context<'_> {
    pub(super) fn discovery(&self, error: TestDiscoveryError) -> ! {
        let stage = match error.code {
            "test.discovery.compile_failed" => TestRunErrorStage::Compile,
            _ => TestRunErrorStage::Discovery,
        };
        self.emit(stage, error.code, error.message, None, error.causes)
    }

    pub(super) fn selection(&self, code: &str, counts: TestSelectionCountsV2) -> ! {
        self.emit(
            TestRunErrorStage::Selection,
            code,
            String::new(),
            Some(counts),
            Vec::new(),
        )
    }

    pub(super) fn abort(
        &self,
        stage: TestRunErrorStage,
        code: &str,
        message: impl Into<String>,
    ) -> ! {
        self.emit(stage, code, message.into(), None, Vec::new())
    }

    fn emit(
        &self,
        stage: TestRunErrorStage,
        code: &str,
        message: String,
        selection: Option<TestSelectionCountsV2>,
        causes: Vec<TestRunDiagnostic>,
    ) -> ! {
        let text = if message.is_empty() {
            code.to_string()
        } else {
            format!("{code}: {message}")
        };
        if matches!(self.report, "json" | "ndjson") {
            let document = test_run_error_document(&TestRunError {
                execution_mode: if self.compat_main {
                    TestExecutionMode::CompatMain
                } else {
                    TestExecutionMode::FirstClass
                },
                stage,
                inputs: self.inputs.to_vec(),
                test_id: self.test_id.map(str::to_string),
                selection,
                diagnostic: TestRunDiagnostic {
                    code: code.into(),
                    message,
                },
                causes,
            });
            println!("{document}");
        }
        fail(text)
    }
}
