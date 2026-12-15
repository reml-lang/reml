# Baseline・契約判断

現在の対応範囲は仕様・API 参照資料を優先します。

- 判定日: 2026-09-18
- 判定: PASS

既存のfile input、実行engine、outcome v2を変更せず、inline inputだけを`CliSourceInput::Inline`として正規化する。公開名は`<command-line>`、digestは受理したUTF-8 bytesのSHA-256、project探索起点は起動workspaceとした。物理fileはengine互換のためだけに管理対象temp directoryへ一度だけ作り、診断・監査・cache・debug mapには公開しない。

CLI境界は`<source>` / `-c <code>` / `--code <code>`のexactly-oneである。欠落・重複・file併用はexit 2、`--`以降はprogram arguments、`reml build -c`は非対応とする。空・不正sourceはCLIで独自判定せずfrontendへ渡す。

親計画のPhase 0 / 1、Track A / Bと2026-08-03 closeoutは完了済みの履歴として保持する。本追補はその完了を再開せず、source入力形態だけを拡張する。
