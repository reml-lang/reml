# ffi-bindgen

C ヘッダーを対象の Clang で解析し、Reml の束縛と JSON マニフェストを生成します。マニフェストには C の宣言と元の型表記、宣言元、ポインタの各段に付いた修飾、依存するヘッダー、実効コンパイル条件、対象外の宣言を記録します。

## 使い方

```sh
cargo run --manifest-path tools/bindgen/Cargo.toml --bin reml-bindgen -- --config reml-bindgen.toml
```

必須の設定は `headers`、`output`、`manifest`。`target` と `sysroot` で対象と SDK を指定し、必要に応じて `include_paths`、`defines`、`compile_commands` から C ビルドと同じ解析条件を渡します。CLI の `--target`、`--sysroot`、`--include-path`、`--define` でも指定できます。`reml.toml` の `[ffi]` からこの設定を参照すると、公開 CLI がソース収集前に束縛を生成します。 [ビルド統合](../../docs/guides/ffi/ffi-build-integration-guide.md)

## C 構造体

自然配置の C 構造体は、フィールドを宣言順に並べた Reml の公開 `struct` として生成します。前方宣言だけの構造体には不透明な型を生成します。C の `enum` には Clang が選んだ基底整数型の `new` 型と列挙定数を作る関数を生成します。

対象の既定の `char` は `c_char` に対応します。C ビルド条件が `char` の符号を明示している場合、生成する署名と構造体フィールドには対応する `c_schar` または `c_uchar` を使います。マニフェストには C の元の型表記を保持します。

C 関数が構造体ポインタを読み取り専用で呼び出し中だけ使う場合は、関数名ごとに引数名を指定できます。C のプロトタイプには `const struct S *` または対応する typedef の形を使います。

```toml
[borrowed_structs]
read_packet = ["packet"]
```

指定した引数には `@ownership` の借用契約を生成します。ポインタを C 側で保持しないことは、C 関数の契約と実装で確認してください。

長さ付きの読み取り専用配列には `buffers.<関数名>` の `kind = "read_only_slice"` を指定し、`parameter` と `length` を対応づけます。C が書き込むバイト列は `kind = "output_bytes"` を選べます。C の成功時に返す実長と失敗値は、使用するラッパーの条件に合わせます。

## ビットフィールドの C アクセサー

```toml
headers = ["settings.h"]
output = "src/Settings.reml"
manifest = "settings.json"
accessor_output = "native/settings-accessors.c"

[bitfield_accessors]
SettingsBits = ["level", "delta"]
```

Clang で確認した各フィールドの幅と符号をマニフェストに記録します。生成する C の getter と setter を元のヘッダーと同じ条件でコンパイルし、オブジェクトを `[ffi].objects` に指定します。setter は値域を検査してから代入します。Reml 側では、対象構造体を表す `ForeignPtr<SettingsBits>` を関数に渡します。生成する宣言は開閉や解放を行わないため、ハンドルの取得・解放は C API の所有契約に従って別途宣言します。

[生成コードの対照](../../dev/ci/interop/verify-bindgen-data.py)では、通常の C コンパイルと `-fshort-enums -funsigned-char` の両方で列挙基底、文字の符号、各フィールドの幅を調べます。[連携試験の実行手順](../../dev/ci/interop/README.md)に従って生成した C と Reml を一緒に実行し、範囲外の書き込みの拒否、隣接フィールドの保持、関数ポインタの戻り値を確認してください。
