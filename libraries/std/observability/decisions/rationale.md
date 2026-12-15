# libraries/std/observability の設計判断

比較時の記録から、この領域の判断と理由を収録しています。現在の規則と対応範囲は仕様・API 参照資料を優先します。

## N140 構造化ログのキー正規化と伏せ字

2026-12-04 JST 採用。ログ直下のフィールド名は ASCII 小文字に揃えて保存する。同じ正規化済みキーを追加すると、返却されるイベントの値を後の値で置き換える。機密名の照合は ASCII の大小を区別せず、キー全体または `.`・`_`・`-` で区切られた境界で行う。`api_key` と `api-key` は内部の区切りを含む機密名として照合する。`request.api_key` の値は `[redacted]` に置き換え、`api_keyring` の値は保持する。 [現行の構築・伏せ字規則](../reference.md#5-redaction) [Pino の対象パス](https://github.com/pinojs/pino/blob/main/docs/redaction.md#path-syntax) [Go の構造化属性](https://pkg.go.dev/log/slog#HandlerOptions)

同じ照合を、フィールド値の入れ子のオブジェクトや配列、診断の `extensions` と `audit_metadata` にも再帰的に適用する。入れ子のキーは元の表記を保持する。たとえば `headers` 内の `Authorization` は名前をそのまま出力し、値を `[redacted]` に置き換える。自由記述のメッセージ本文はそのまま扱い、伏せ字を期待する値は構造化フィールドに渡す。 [伏せ字の対象と適用時点](../reference.md#5-redaction)

伏せ字の処理を、ログへの保持、バイト数の計算、キューへの追加より前に行う。標準 JSON のキー順とエスケープの規則で符号化し、引用符やエスケープを含む UTF-8 バイト数を実際にキューへ入れる表現と揃える。フィールド値は符号化後の 4,096 バイトまで受理し、4,097 バイトは `LimitExceeded` とする。 [標準 JSON の符号化](../../encode/reference.md) [ログの有限上限](../reference.md#6-有限上限) [JSON の正準化の先例](https://www.rfc-editor.org/rfc/rfc8785.html#section-3.2)

反映時には、大小文字だけが異なる直下キーの置換、複合名の境界、入れ子の表記保持を確認する。同じ架空の値を構造化フィールド、診断の両メタデータ、自由記述メッセージに渡し、伏せ字の範囲を対照する。改行や非 ASCII 文字を含む JSON で、計数と配送するバイト列が一致し、上限ちょうどと上限超過が区別されることを確認する。 F400の実行台帳
