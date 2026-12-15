# 文書に残る表記の互換性

[旧版の作例](documents/)は、過去に受理した型名や別名を解決するための試験入力です。取り込み時のパーサーで認識した別名の ID を重複も含めて照合します。互換表記がない例の[構文回帰試験](../../compiler/frontend/tests/regression/documents.json)は、同じコマンドで別々に実行できます。

```sh
node dev/scripts/examples_audit/document_cases.mjs compatibility
node dev/scripts/examples_audit/document_cases.mjs regression
```

[検査スクリプト](../../dev/scripts/examples_audit/document_cases.mjs)は Cargo から `reml_corpus_audit` を実行します。ビルド済みの実行ファイルを使う場合は `REML_CORPUS_AUDIT` にそのパスを指定してください。両試験で[互換性の期待値](documents.json)または構文回帰の期待値にある旧 ID、構文解析の完了、診断数、互換表記の ID を比較します。入力には式や宣言の断片を含み、単体で実行できることを要求しません。

[元の文書と入力の対応表](../conformance/documents/manifest.json)にある `purpose` で試験群を選びます。同じファイルの別名は一度だけ解析します。仕様変更によって結果が変わった場合は、影響を受けた ID ごとに根拠を確認して期待値を更新します。
