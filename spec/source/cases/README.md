# 字句と名前解決の適合例

規則上の期待値を入力と同じ分野で管理します。ルートで次のコマンドを実行してください。

```sh
python3 dev/examples/check_conformance.py --area source
```

規則の検査では、受理、拒否、警告を区別します。診断は規則が要求するコードを照合し、表示や行番号は固定しません。旧入力の終了状態と診断列は[別の手順](../../../tests/conformance/core.md)で比較します。

| 規則 | 入力 | 期待する結果 |
| --- | --- | --- |
| [モジュールと名前解決](../modules.md) | [bnf-usedecl-super-root-invalid](core/module_use/bnf-usedecl-super-root-invalid.reml) | 拒否 `language.use.invalid_super` |
| [モジュールと名前解決](../modules.md) | [library-layer-names-ok](core/module_use/library-layer-names-ok.reml) | 受理、終了値 0 |
| [モジュールと名前解決](../modules.md) | [library-module-moved](core/module_use/library-module-moved.reml) | 拒否 `language.module.moved` |
| [モジュールと名前解決](../modules.md) | [library-module-unknown](core/module_use/library-module-unknown.reml) | 拒否 `language.module.item_unresolved` |
| [モジュールと名前解決](../modules.md) | [S1-1-B1-E01-module-header](matrix/S1-1-B1-E01-module-header.reml) | 受理 |
| [モジュールと名前解決](../modules.md) | [S1-1-B2-E02-use-name-conflict](matrix/S1-1-B2-E02-use-name-conflict.reml) | 拒否 `language.use.name_conflict` |
| [モジュールと名前解決](../modules.md) | [S1-1-B2-E03-reexport-conflict](matrix/S1-1-B2-E03-reexport-conflict.reml) | 拒否 `language.use.name_conflict` |
| [ソーステキストと字句](../source-text.md) | [bnf-literal-string-raw-multiline](core/literals/bnf-literal-string-raw-multiline.reml) | 受理 |
| [ソーステキストと字句](../source-text.md) | [leading-variant-ok](core/lines/leading-variant-ok.reml) | 受理、終了値 0 |
| [ソーステキストと字句](../source-text.md) | [S1-1-A1-E01-utf8-string](matrix/S1-1-A1-E01-utf8-string.reml) | 受理 |
| [ソーステキストと字句](../source-text.md) | [S1-1-A2-E01-whitespace-comments](matrix/S1-1-A2-E01-whitespace-comments.reml) | 受理 |
| [ソーステキストと字句](../source-text.md) | [S1-1-A3-E02-bidi-ident-reject](matrix/S1-1-A3-E02-bidi-ident-reject.reml) | 拒否 `unicode.invalid_identifier` |
| [ソーステキストと字句](../source-text.md) | [S1-1-A3-E03-reserved-ident-reject](matrix/S1-1-A3-E03-reserved-ident-reject.reml) | 拒否 `parser.ident.reserved_keyword` |
| [ソーステキストと字句](../source-text.md) | [S1-1-A3-E04-released-keyword-names](matrix/S1-1-A3-E04-released-keyword-names.reml) | 受理、終了値 0 |
| [ソーステキストと字句](../source-text.md) | [S1-1-A3-E05-macro-declaration-reject](matrix/S1-1-A3-E05-macro-declaration-reject.reml) | 拒否 `parser.top_level_expr.disallowed` |
| [ソーステキストと字句](../source-text.md) | [S1-1-A4-E01-numeric-literals](matrix/S1-1-A4-E01-numeric-literals.reml) | 受理 |

[旧 ID との対応表](../../../tests/conformance/cases.json)には、字句と名前解決に移した旧基本例と規則別の入力 36 件を記録しています。表にない例は処理系の回帰確認用です。標準出力や規則上の根拠がない場合は未判定として扱います。

## 検査に使う期待値

[機械可読の期待値](expectations.json)
