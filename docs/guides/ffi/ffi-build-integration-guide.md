# C 連携のビルド統合

## OS のライブラリを使う

OS が提供するライブラリは、ソースの `extern` の前に `@link` で指定する。`reml.toml` は要らず、1つのファイルだけでも実行できる。

```reml
@link(framework: "AudioToolbox")
extern "C" {
  fn AudioComponentCount(description: Option<CPtr<u8>>) -> u32;
}

fn main() -> int = unsafe {
  let _ = println("{AudioComponentCount(None)}")
  0
}
```

```sh
reml run --engine aot --capability ffi --capability native audio.reml
```

macOS のフレームワークには `framework`、`-l` で指定するライブラリには `library` を使う。複数あれば `@link` を繰り返す。別のモジュールやパッケージに書いた指定も、そのまま効く。

| 使うもの | 指定する場所 |
| --- | --- |
| OS のライブラリ | ソースの `@link` |
| 自作の C コード、自分で入れたライブラリ | `reml.toml` の `[ffi]` |

フレームワークは macOS でだけ使える。ほかの OS にも対応するコードでは、`@cfg(target_os: "macos")` を一緒に書く。 [OS ごとに指定する例](../../../spec/boundaries/cases/ffi/extern-link.reml) ・ [詳しい規則](../../../spec/boundaries/native-interop.md#外部関数の宣言extern)

## プロジェクトの設定

プロジェクトの `reml.toml` に、束縛生成の設定と C のリンク入力を記述する。以下は macOS arm64 の LLVM AOT の例。[束縛生成と静的ライブラリの試験手順](../../../dev/ci/interop/README.md)で実行結果を照合できる。

```toml
[project]
name = "c-client"
version = "0.1.0"
capabilities = ["ffi"]

[build]
entry = "src/main.reml"

[ffi]
bindgen = "reml-bindgen.toml"
objects = ["native/bridge.o"]
libraries = ["z"]
```

`bindgen` は任意で、`reml-bindgen` の設定ファイルをプロジェクトルートから指定できる。生成する `.reml` は `build.source_root` の配下に置く。既定のソースルートは `src/`。`reml check .`、`reml run --engine aot --capability ffi .`、`reml build .` は、設定があればソース収集前に `reml-bindgen` を起動する。実行ファイルは `PATH` または `REML_BINDGEN` で指定できる。

`objects` にはリンクするオブジェクトファイルやアーカイブへのパスを、`libraries` にはプラットフォームのリンカーが検索するライブラリ名を並べる。C 側のコンパイルと `reml-bindgen` で、ターゲット、SDK、マクロ、インクルード順を揃える。 [bindgen の設定](../../../tools/bindgen/README.md)

生成マニフェストには、Clang の版、対象、実効引数、C の宣言と型、間接インクルードを含む依存ヘッダー、それらから計算した入力ハッシュを記録する。同じ条件での再生成は既存の生成物をそのまま使う。生成した束縛の名前にカーソルを合わせると、元の C 宣言と記録したバッファ契約を確認できる。 [生成・再生成・実行の対照](../../../dev/ci/interop/verify-bindgen.py)

## C から呼ぶ静的ライブラリ

`[ffi.exports]` に、C が呼ぶ名前と、対応する Reml の公開関数の名前を書く。macOS arm64 の `reml export-c . --output-dir <出力ディレクトリ>` は `reml_exports.h` と `libreml_exports.a` を生成する。固定幅の整数・浮動小数点・真偽値と、戻り値の `()` を使える。C の `main` と、利用するランタイムの依存ライブラリをリンクする。`@link` を使う場合は、追加で必要なリンカの引数がコマンドの出力に表示される。

呼び出すスレッドで `reml_export_initialize()` を実行し、終了時に `reml_export_shutdown()` を呼ぶ。各公開関数は `enum reml_export_status` を返す。値を返す関数は、成功したときに限り出力先に代入する。Reml の `panic` は `REML_EXPORT_PANIC` として受け取れる。 [C からの対照](../../../dev/ci/interop/verify-export-c.py)
