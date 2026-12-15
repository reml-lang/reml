//! LSP の公開状態型を検証する。通信ループと内部状態の対照はライブラリ内で実行する。

#[test]
fn public_state_api_identity_and_defaults() {
    use reml_lsp::server::{LspServerError, LspServerState, LspSessionState};
    let state = LspServerState::new();
    let default = LspServerState::default();
    assert_eq!(state.session(), LspSessionState::WaitingInitialized);
    assert_eq!(state.session(), default.session());
    assert_eq!(state.documents(), default.documents());
    assert_eq!(state.documents().iter().count(), 0);
    assert_eq!(
        std::any::type_name::<LspServerState>(),
        "reml_lsp::server::LspServerState"
    );
    assert_eq!(
        std::any::type_name::<LspSessionState>(),
        "reml_lsp::server::LspSessionState"
    );
    assert_eq!(
        std::any::type_name::<LspServerError>(),
        "reml_lsp::server::LspServerError"
    );
    assert_eq!(state.clone().documents(), state.documents());
}
