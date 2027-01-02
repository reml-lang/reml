//! 資源のハンドルを扱う `std.gpu`、`std.gui.native`、`std.audio` の、型検査とネイティブで共有する情報。

use std::collections::BTreeMap;
use std::sync::LazyLock;

use reml_api_ids::StdApiId;

use super::{audio_catalog, gpu_catalog, gui_catalog, net_http_server_catalog};
use crate::stdlib::Ownership;

/// 引数の所有権。ほかの操作には `None` を返す。
pub fn native_parameter_ownership(id: StdApiId, index: usize) -> Option<Ownership> {
    static PARAMETERS: LazyLock<BTreeMap<StdApiId, Vec<Ownership>>> = LazyLock::new(|| {
        audio_catalog::values()
            .map(|path| (path, audio_catalog::signature(path)))
            .chain(gpu_catalog::values().map(|path| (path, gpu_catalog::signature(path))))
            .chain(gui_catalog::values().map(|path| (path, gui_catalog::signature(path))))
            .map(|(path, signature)| {
                (
                    StdApiId::from_canonical_path(path),
                    signature.ownership.parameters,
                )
            })
            .collect()
    });
    PARAMETERS.get(&id)?.get(index).copied()
}

/// 起動時の権限を引数の最後に受け取るシンボルか。
pub fn takes_launch_id(symbol: &str) -> bool {
    audio_catalog::takes_launch_id(symbol)
        || gpu_catalog::takes_launch_id(symbol)
        || gui_catalog::takes_launch_id(symbol)
        || net_http_server_catalog::takes_launch_id(symbol)
}
