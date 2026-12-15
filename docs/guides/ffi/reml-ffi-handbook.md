# FFIのビルド前後に確認すること

RemlとCを接続する際は、同じ対象環境とABIで生成・コンパイルした宣言と成果物を使います。設計と所有権は[Remlプログラミング V14](../../books/programming/volumes/V14-interop-execution.md)、型・呼出規約と利用条件は [`std.interop`](../../../libraries/std/interop/reference.md) と[ネイティブ相互運用の言語仕様](../../../spec/boundaries/native-interop.md)で確認できます。

## バインディングとリンク

1. Cヘッダーを解析するときは、対象とSDK、インクルードパス、マクロ定義をCのビルドとそろえます。生成した宣言とC側の型、構造体フィールドの順序とABIを照合します。 [束縛の生成](../../../tools/bindgen/README.md)
2. 借用期間、サイズ、NULLの扱い、解放する側を宣言とラッパーで明示します。Cから受け取ったハンドルには、取得元が公開する解放操作を対応させます。 [所有権と安全性](../../../libraries/std/interop/reference.md#43-所有権境界)
3. 外部コードとリンクし、対象環境で動作を確認します。CからRemlを呼び出す場合は、公開名とCヘッダーに現れる型も確認します。 [FFIのビルド手順](ffi-build-integration-guide.md)

<a name="7-テストと検証"></a>

## テストと検証

正常な入出力に加え、ラッパーの失敗分岐、借用終了、解放、コールバックの結果を個別に確認します。外部コンパイラでC側のサニタイザーを有効にする場合は、リンク条件もそろえ、その実行で観測できた範囲を記録します。処理系の回帰では、[外部資源が終了時に解放される場合](../../../tools/reml/tests/fixtures/reliability/io/verify_ffi_resource_exit.sh)と[コールバックの結果を受け取る場合](../../../tools/reml/tests/fixtures/reliability/io/verify_ffi_callback_result.sh)のfixtureがあります。 [CIで確認する契約](../../../libraries/std/interop/reference.md#97-ci-と監査要件)

旧本文に含まれるABI案・監査案は、このファイルのGit履歴から参照できます。

<a name="1-適用範囲と位置付け"></a>
<a name="2-abiデータレイアウトの要約"></a>
<a name="3-効果タグと-unsafe-境界"></a>
<a name="4-リンクとビルドの手順"></a>
<a name="5-所有権とライフタイム契約"></a>
<a name="6-監査可観測性"></a>
<a name="8-今後の拡張予定"></a>
<a name="9-unsafe-ポインタ運用ガイド"></a>
<a name="91-ポインタ型マッピング"></a>
<a name="92-安全ラッパ設計指針"></a>
<a name="93-寿命とリファレンスカウント"></a>
<a name="94-メモリレイアウトと整列制約"></a>
<a name="95-チェックリストとサンプル"></a>
<a name="10-ffiargs--ffivalue-とシリアライズヘルパ"></a>
<a name="11-監査テンプレートと-capability-連携"></a>
<a name="111-capability-登録チェックリスト"></a>
<a name="112-プラットフォーム別注意事項"></a>
<a name="113-capabilityhandle-の型付き-api"></a>
<a name="12-今後の拡張ロードマップ"></a>
<a name="10-効果ハンドラによるスタブ化実験段階"></a>
<a name="101-stage-運用フロー"></a>
<a name="102-監査テンプレート"></a>
