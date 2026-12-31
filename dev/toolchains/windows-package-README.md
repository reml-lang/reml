# Windows x64 向け Reml コンパイラ

このディレクトリは `x86_64-pc-windows-msvc` 向けの開発用パッケージです。

- `reml.exe` はコンパイルと実行に使う CLI です。
- `reml_frontend.exe` と `reml_backend.exe` はソース解析と LLVM コード生成を担当します。
- `reml_orc_executor.exe` は分離型 ORC JIT の実行ファイルです。
- `reml_mir_dap.exe` は MIR デバッガです。`reml.exe debug --dap` と同じプロトコルで通信します。
- `reml_runtime.dll` は実行時の依存ライブラリです。ORC の実行ファイルと同じディレクトリに置いてください。
- `reml_runtime_native.lib` と `reml_runtime_rust.lib` は AOT のリンク入力です。

PowerShell で `.\reml.exe run --engine mir examples\add.reml` を実行すると動作を確認できます。ORC の実行ファイルには LLVM のコードが組み込まれています。

AOT には Visual Studio 2022 の MSVC ツールチェーン、Windows SDK、Visual C++ ランタイム、LLVM 19.1 の `opt`、`llc`、`clang-cl`、`lld-link` が必要です。MSVC と Windows SDK の開発環境を有効にし、LLVM の実行ファイルを PATH に追加してください。QBE を選ぶ場合は、QBE 1.3 を PATH に追加するか `REML_QBE` に指定し、LLVM の `llvm-mc` も利用できるようにしてください。

Reml の許諾は `licenses\LICENSE`、条文は `licenses\LICENSE-MIT` と `licenses\LICENSE-APACHE` にあります。第三者の表示の一覧は `licenses\THIRD_PARTY_LICENSES.md`にあります。再配布の前に、実際に含めたライブラリと個別の表示を照合してください。
