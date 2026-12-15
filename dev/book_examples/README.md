# 書籍の掲載コードと作例の照合

[`check.mjs`](check.mjs)は次を検査する。

- [作例一覧](../../docs/books/programming/examples/manifest.csv)のID、kind、validation、path。
- `feature_contract`と`feature_observation`の組で、構文受理と対象機能の実行到達を分離する。`none/not-required`は機能証拠に数えず、`trait-qualified-dispatch/mir-exit:N`はMIR実行の終了値まで照合する。
- runnableとexercise solutionのpublic check/test/MIR run。release profile、experimental effects、Beta不足のnegative laneはそれぞれ`check-release`、`check-experimental-run`、`check-experimental-beta-fail`で固定する。
- compile-failのexitとdiagnostic code。
- Markdownの`book-example` marker直後にあるコードと正本fixtureの一致。

runtime-failとplatform-specificはmanifest上で独立kindとして扱い、該当巻でfixtureを追加する。schematicはvalidationを`sync-only`にし、本文で実行不能と明示する。`effect-handler-resume-nested` oracleはnested handlerのresumeとnon-resume abortをMIRで検証するが、algebraic effectsのstable昇格を意味しない。

リポジトリのルートで `node dev/book_examples/check.mjs --sync-only` を実行すると、[巻別原稿](../../docs/books/programming/README.md)と作例を照合する。CLI による実行と診断は[作例の検証手順](../../docs/books/programming/examples/README.md#検証)に従う。
