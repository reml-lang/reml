# Reml IDE

このディレクトリは、Electron 版 Reml IDE の実装領域です。旧 repository path は `tools/ide/prototype-v5` でした。

## 目的

- `prototype-v3` の UI / UX と機能導線を継承しつつ、実行基盤を **Tauri + OS WebView** から **Electron + Chromium** へ移した正式な desktop IDE として継続改善する。
- `prototype-v4` の native Rust 路線とは別に、Web 技術ベースの実用的な Electron 版 Reml IDE を育てる。
- Reml 固有の workspace / LSP / execution は引き続き Rust 側へ置き、Electron 側は shell / preload / renderer 境界に責務を限定する。

## ディレクトリ責務

- `src/main/`
  - Electron main process。
  - ウィンドウ起動、IPC 登録、Rust sidecar 管理。
- `src/preload/`
  - `contextBridge` 経由で renderer に公開する安全な API。
- `src/renderer/`
  - React renderer。
  - 現時点では最小 shell と backend health 状態の表示。
- `rust/`
  - Rust sidecar。
  - JSON line ベースの request / response / event モデルの最小実装。

## 現在の状態

- Electron + React + Monaco Editor + Rust sidecar の IDE shell として動作する。
- workspace tree、document open / edit / save、Explorer actions、session restore、Command Palette、workspace search、Problems / Output を備える。
- Rust sidecar から task event stream を renderer へ forward し、`check` / `build` / `run` の進行ログを逐次表示する。
- LSP diagnostics / hover / definition / completion / references / document symbols / rename / formatting / code action を IDE API と Monaco provider に接続している。
- コマンドパレットの「現在ファイルのテストを実行」と「現在ファイルの互換 main テストを実行」は、実行結果を Output の Run に表示する。第一級テストは宣言・選択件数、互換 `main` は起動・検査・操作件数を表示する。 [公開テスト結果の仕様](../../reml/reference/package-manager-cli.md#7-reml-test-第一級test選択契約)
- native menu / shortcut、RightSidebar の Outline / References、toast 通知の最小基盤を備える。
- Phase C の入口として Rust sidecar 常駐 Project Index を追加し、workspace open / file watcher event に合わせて `.reml` file と最小 symbol / module dependency を index する。workspace symbol / references / rename preview は LSP の open document 結果に加えて Project Index の cached scan を fallback / 補完として使う。Project Index references は `reml_frontend` parser AST 由来の top-level symbol / use alias / namespace 情報と関数 local scope 推定を使い、local `let` / function parameter は同一関数 range に限定する。

## frontend LSP 対応表

`tools/ide/desktop` は Rust sidecar が `reml_frontend --lsp --stdio` へ LSP request を中継し、renderer は initialize result の capability を source of truth として provider / command を有効化する。

| LSP 機能 | IDE sidecar / renderer | `reml_frontend --lsp --stdio` | 備考 |
| --- | --- | --- | --- |
| initialize capability detection | yes | yes | `LspProcessState.capabilities` として renderer に渡す。 |
| `textDocument/didOpen` / `didChange` / `didSave` | yes | yes | auto save 時は未送信 content があれば `didChange` 後に `didSave` を送る。 |
| `textDocument/publishDiagnostics` | yes | yes | parser diagnostics を Problems panel に表示する。 |
| `textDocument/hover` | yes | yes | diagnostics 由来の最小 hover。 |
| `textDocument/completion` | yes | yes | parser expected alternatives 由来の最小 completion。 |
| `textDocument/definition` | yes | yes | top-level definition の最小 jump。 |
| `textDocument/semanticTokens/full` | yes | yes | keyword / declaration token の最小実装。legend は server response を優先する。 |
| `textDocument/inlayHint` | yes | yes | 型注釈なしの `let` / `var` / `const` 束縛に最小 hint を返す。 |
| `textDocument/references` | yes | yes | 現時点では LSP セッション上の open document 群から識別子一致を検索する。 |
| `textDocument/documentSymbol` | yes | yes | AST 由来のトップレベル symbol と一部 nested symbol を Outline / palette に返す。 |
| `textDocument/rename` | yes | yes | 現時点では LSP セッション上の open document 群から識別子一致の WorkspaceEdit を返す。 |
| `textDocument/formatting` | yes | yes | 行末空白除去、LF 正規化、末尾改行を行う最小 document formatting。 |
| `textDocument/rangeFormatting` | yes | yes | 選択範囲内の行末空白除去と改行正規化を行う最小 range formatting。 |
| `textDocument/codeAction` | yes | yes | formatting fix と parser expected token 由来の最小 Quick Fix を返す。 |
| `textDocument/signatureHelp` | yes | yes | call site の callee から同一 document 内 function signature を返す最小実装。 |
| `workspace/symbol` | yes | yes | 現時点では LSP セッション上の open document 群から symbol を検索する。 |
| `workspace/executeCommand` | yes | yes | `reml.formatDocument` / `reml.refreshDiagnostics` の最小 command を実行する。 |

## 既知制約

- Output panel の raw log section は xterm.js ベースで表示する。
- LSP rename は text edit の WorkspaceEdit に対応する。file operation を伴う WorkspaceEdit は未対応。
- LSP capability は `reml_frontend --lsp --stdio` 側の実装状況に依存する。未対応 capability は UI 側では no-op として扱う。
- semantic tokens / inlay hints は frontend 側も最小対応済みだが、構文木・型推論結果に基づく精密化は未対応。
- Outline は active file に対する手動 refresh で更新する。

## 標準・公式APIの導入候補

通常補完は、読み込んだ名前空間から呼べるAPIを表示する。未導入のAPIは操作名や用途で探せる。例えば「正規化」で `std.text.unicode.normalize` を選ぶと、呼び出し名と `use std.text.unicode as Unicode` が挿入される。

公式・プロファイルパッケージの依存と対象環境をLSPに渡すには、ワークスペースの `.reml/lsp.json` に `packageLock`、`traitArtifacts`、`target` を指定する。パスはワークスペースを起点とする。変更はLSPの再起動後に反映する。

```json
{
  "packageLock": "reml.package-resolution.json",
  "traitArtifacts": [
    { "alias": "Net", "path": "artifacts/net.trait.json" }
  ],
  "target": "native"
}
```

導入候補にはロックに登録された依存の別名を使う。依存未解決または対象外の場合は、候補に条件を表示する。


## 想定コマンド

依存導入:

```bash
cd tools/ide/desktop
npm install
```

開発起動:

```bash
npm run dev
```

renderer 型チェック:

```bash
npm run typecheck
```

Rust sidecar 型確認:

```bash
cargo check --manifest-path tools/ide/desktop/rust/Cargo.toml
```

## Run Configurations

`tools/ide/desktop` は workspace 内の `.reml/ide/run-configurations.json` を読み、保存済みの実行対象を Run Configurations panel に表示する。schema は `tools/ide/schemas/ide-run-configurations.schema.json` を参照する。

例:

```json
{
  "$schema": "../../../tools/ide/schemas/ide-run-configurations.schema.json",
  "version": 3,
  "configurations": [
    {
      "id": "sample-main",
      "name": "Sample main",
      "target_path": "samples/main.reml",
      "engine": "mir",
      "profile": "deterministic",
      "capabilities": [],
      "args": ["--example"],
      "env": {
        "REML_LOG": "debug"
      },
      "cwd": ".",
      "stdin": "",
      "timeout_ms": 10000,
      "engine_options": {
        "max_steps": 1000000,
        "max_call_depth": 256,
        "max_allocation_bytes": 268435456,
        "trace": true,
        "deterministic_seed": 7
      }
    }
  ]
}
```

`engine`は`aot` / `llvm_jit` / `mir`、`profile`は`normal` / `deterministic` / `debug` / `const`を指定する。Runは全方式で正準`reml run`を利用し、Outputへengine、profile、termination、program exit status、diagnostic、timing、audit、artifact情報を表示する。利用可能性は`reml engine inspect --output json`から取得し、利用不能な方式を暗黙に別方式へ切り替えない。

- LLVM JITには`capabilities: ["jit"]`が必須で、既定は`isolation: "executor"`。`in_process`はenvironment継承への明示同意が必要。
- MIRではstep / call depth / allocation / wall time budget、trace、deterministic seedを設定できる。`const` profileにはeffect Capabilityを付与できない。
- DebugはAOTで`lldb-dap`、MIRで`reml_mir_dap`を使用する。LLVM JIT Debugは未supportで、AOT/MIRへfallbackしない。
- version 1 / 2はmemory上で読み取れる。workspace fileはSaveまで変更せず、保存時にversion 3のsnake_caseへ正規化し、旧`backend`を出力しない。

## 補足方針

- Phase 0 では transport とディレクトリ責務の固定を優先する。
- renderer から Node / Electron API を直接触らせない。
- preload は安全な wrapper API のみを公開する。
