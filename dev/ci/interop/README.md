# macOS arm64 の C 連携試験

[開発環境の準備](../../../docs/guides/tooling/macos-development-setup.md)に従って LLVM、PCRE2 と実行系を用意し、[C 束縛の生成器](../../../tools/bindgen/README.md)をビルドする。既定ではシステムの一時領域を使う。変更するときは `TMPDIR` に書き込み可能なディレクトリを指定する。既定のデバッグ用実行ファイルを使わない場合は `REML` と `REML_BINDGEN` に絶対パスを設定する。

リポジトリのルートで個別に実行する。

```sh
python3 dev/ci/interop/verify-bindgen.py
python3 dev/ci/interop/verify-bindgen-data.py
python3 dev/ci/interop/verify-export-c.py
```

- [束縛生成](verify-bindgen.py)は [C ヘッダー](../../../spec/boundaries/cases/ffi/bindgen-api.h)と[呼び出し例](../../../spec/boundaries/cases/ffi/bindgen-main.reml)を使う。入力が同じ場合の再現性、間接ヘッダーの変更時の再生成、ターゲットによる差、LLVM AOT での終了値 42 を照合する。
- [列挙・ビットフィールドの照合](verify-bindgen-data.py)は [宣言](../../../spec/boundaries/cases/ffi/bindgen-data.h)、[実装](../../../spec/boundaries/cases/ffi/bindgen-data.c)、[呼び出し例](../../../spec/boundaries/cases/ffi/bindgen-data.reml)を使う。列挙基底と文字の符号を変えた2構成で生成内容を調べ、各構成で範囲外の値の拒否、隣の値の保持とコールバックの終了値42を確認する。
- [C 向けの書き出し](verify-export-c.py)は [公開関数](../../../spec/boundaries/cases/ffi/c-export.reml)から生成したヘッダーと静的ライブラリを [C の main](../../../spec/boundaries/cases/ffi/c-export-main.c)にリンクする。初期化、異常終了時の扱い、再呼び出し、終了値 42 を照合する。
