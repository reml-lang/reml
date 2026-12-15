# Reml の配布手順

ビルドした CLI とデバッガの動作は[配布配置の検査](../../tests/distribution/README.md)で確認します。ここでは OS ごとのパッケージを組み立て、実際に同梱した実行ファイルと表示を確認します。作業中の `CARGO_TARGET_DIR` がある場合は、ビルドからパッケージ作成まで同じ設定にします。

macOS と Windows の両方で[同梱する表示の一覧](licenses.txt)にあるファイルをリポジトリのルートから配布先の `licenses/` にコピーし、内容を原本と照合します。第三者の表示の一覧は含めた依存物ごとの許諾条文を兼ねません。再配布前に [Rust 依存物の表示](../../libraries/native/notices/README.md)と LLVM、PCRE2、その他の同梱物の表示を確認してください。

## Windows x64

[Windows の構築手順](../toolchains/build-windows-compiler.ps1)で試験した実行ファイルを[配布スクリプト](../toolchains/package-windows-compiler.ps1)でまとめます。既定のデバッグ構成では次のように実行します。

```powershell
./dev/toolchains/build-windows-compiler.ps1
./dev/toolchains/package-windows-compiler.ps1
```

出力先は `artifacts/windows-x64-debug/` です。作り直すときは同名の配布先を置き換えます。配布したデバッガの起動と、同梱した `examples/add.reml` の MIR・LLVM JIT 実行を確認します。PCRE2 の表示には vcpkg の `installed/x64-windows/share/pcre2/copyright` を使います。AOT の追加要件は[同梱する利用手順](../toolchains/windows-package-README.md)に記載しています。

## macOS IDE 配布

Electron 版 Reml IDE を `.app` 化し、同梱 toolchain 付きの `.dmg` / `.zip` を生成する入口は以下です。

```bash
dev/release/macos/package_ide.sh --arch universal
```

- IDE 実装パス: `tools/ide/desktop/`
- 出力先: `reports/build-artifacts/macos-distribution/<timestamp>/dist/`
- 同梱先: `.app/Contents/Resources/reml-toolchain/`
- 同梱バイナリ: `reml`, `reml_orc_executor`, `reml_mir_dap`, `reml_frontend`, `remlc`, `reml_backend`, `reml_ide_backend`, `clang`, `llc`, `opt`, `ld64.lld`, `lldb-dap`
- 署名: `CSC_NAME` があれば `electron-builder` に渡し、未設定なら unsigned 成果物を作成します。
- Notarization: `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`, `APPLE_TEAM_ID` が揃う場合だけ有効化する想定です。
- `lldb-dap` は `LLDB_PREFIX`、`LLVM_PREFIX`、Homebrew LLVM、PATH の順で解決します。配布用 build では再配布可能な LLVM/LLDB 由来のものを指定してください。
- package 後に `dev/release/macos/verify_packaged_toolchain.sh` が `.app` 内の同梱 toolchain を検証します。
- Apple macOS SDK は法務確認なしには同梱しません。ネイティブリンクには `SDKROOT` または Xcode / Command Line Tools の SDK が必要です。

## TODO
- [ ] GPG/Authenticode/Apple notarization の手順を整理
- [ ] チェックサム生成や配布自動化スクリプトを追加
- [ ] 機密情報の取り扱いルールを明記
