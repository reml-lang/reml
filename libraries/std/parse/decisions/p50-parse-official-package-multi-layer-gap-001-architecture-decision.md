# P50 official parse tooling 第1 slice C1設計判断

現在の対応範囲は仕様・API 参照資料を優先します。

`official.parse.tooling`は独立した`reml-official-parse@0.1.x` packageとし、core stdやcompiler内部parserからのambient fallbackを持たない。`Parser<T>`は`std.parse`、`Diagnostic`は`std.errors`の既存identityを再利用する。`std.tools.lsp.diagnostic`は別ID・別目的のconstructorであり互換面に含めない。

packageは`SourceDocument`、`ToolingParseOptions`、`TextChange`のreadonly recordと、provider-issued opaqueな`ToolingParse<T>`、`ConcreteSyntaxTree`、`SourceMap`、closed sum `ToolingError`を所有する。旧draftでは失敗を表せなかったため、`parse_document`と`update`は`Result<ToolingParse<T>, ToolingError>`へ補正し、accessor 3件はsnapshotをborrowする。

`TextChange`は旧documentのUTF-8 byte offsetと`expected_version`を持つ。全changeは同一version、昇順、非重複、範囲内、UTF-8 scalar境界でなければならない。全rangeは旧textに対して適用し、成功したnon-empty updateだけversionを1進める。失敗時は旧snapshotを変更せずsuccessorも公開しない。

5 routeはいずれも末尾にversioned descriptor bundleを受ける。bundleのartifact identityとsnapshot witnessを入力観測前に検証し、返却opaque値は共通release symbolで独立所有する。C2はDarwin arm64の独立C consumerでdescriptor、snapshot/accessor、stale/overlap/UTF-8/limit、owner balanceを実証し、Wasmはunsupportedでfail-closeする。
