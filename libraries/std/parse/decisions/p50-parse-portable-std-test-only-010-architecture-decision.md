# P50 parse test-only 010 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 決定

8 APIは既存の5 direct-native routeと3 custom LLVM routeを再利用し、別identity、fallback、新しいnative symbolを追加しない。authoring contract ownerを`p50-parse-test-only-010`へ固定する。Parser、IdentifierProfile、LexerOutput、Str、Located、callbackはborrowed input、Boolはcopy、返却されるLexProfile、Parser、Str、Result、Located graphはowned resultとする。

`lex_profile.new`のtyped ARCはwhitespace parserを共有保持してidentifier profileをsnapshotする。`lexeme` / `lexeme_with`は引数順だけが異なり、space/bodyの両parserを共有保持する。`located`の生成parserと`location.map`の返却recordはnested ownerを保持し、caller ownerを消費しない。

## 意味境界

- `lexeme` 2面はbody成功後にspaceを試し、body値だけを返す。spaceの非消費・非commit失敗は空白なしとして許容し、消費またはcommit後の失敗は伝播する。
- `lexer_spec.decode`はUTF-8/schema/compile failureをowned `Err(Str)`へ、`lexer_output.to_json`はborrowed outputのsemantic/lossless射影を独立owned `Str`へ固定する。不正carrierを正常な空出力へ丸めない。
- `line_ending`はLFとCRLFを1単位で受理し、裸CRと通常文字を非消費・非commitで拒否する。
- `location.map`は正準Located schema、3-field、Span、Bool marker、closure tagをfield accessとcallbackより先に検査する。有効入力ではcallbackを一度だけ呼び、span/markerと新しい値を保持するowned Locatedを返す。

## Target

C2ではdirect runtime success/failure/lifecycleとDarwin arm64 LLVM AOTをfreshに実行する。Wasm full parser provider未接続はfail closedとし、Linux、Windows、JIT、interpreterはnot-auditedを維持する。
