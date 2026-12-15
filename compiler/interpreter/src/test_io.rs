//! テストごとに初期化するメモリファイルと、操作ごとの提供条件。

use crate::HostMode;
pub use reml_runtime_core::test_io::{TestIoBehavior, TestIoFixture, TestIoOperation};

impl HostMode {
    /// 実行前のホストへフィクスチャを読み込む。実ファイルを扱うホストには設定できない。
    pub fn set_test_io_fixture(&mut self, fixture: &TestIoFixture) -> bool {
        let Self::Deterministic {
            files, io_fixture, ..
        } = self
        else {
            return false;
        };
        files.clone_from(&fixture.files);
        *io_fixture = Some(fixture.operations.clone());
        true
    }

    pub(crate) fn has_test_io_fixture(&self) -> bool {
        matches!(
            self,
            Self::Deterministic {
                io_fixture: Some(_),
                ..
            }
        )
    }
}
