# P50 parse test-only 023 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

状態: `APPROVED_FOR_C2`

8 APIは`p50-parse-test-only-023`の完全署名を正本とする。literal/takeの数値・Bool引数はcopy、`symbol` / `symbol_with`のspace parserと文字列はborrowし、生成parserと成功文字列はownedで返す。

`std.parse.take`はtext入力のUTF-8 byte数を取る`Parser<Str>`である。binary取得は`std.parse.bytes.take`へ分離する。`take(0)`と`take_codepoints(0)`はowned空`Str`による非消費成功、負値・入力不足・`take`の非UTF-8境界は丸めず非消費失敗とする。`take_codepoints`はUnicode scalar数を数える。

`string_lit`はReml escapeをdecodeし、rawはbodyを無変換で返す。raw hash levelは0〜255、multilineは空行を除いてASCII space/tabの共通indentを除去する。開始delimiter不一致だけを非消費failureとし、開始後の不正escape・不正scalar・未終端は消費済みfailureにする。batch runtimeとv1共有parse-planは同一規則を使う。literal bodyは非有界なのでbounded-window v2は`unsupported_plan`へfail-closeし、batchやv1へfallbackしない。

`symbol(Parser<Unit>, Str)`と`symbol_with(Str, Parser<Unit>)`は引数順だけが異なる同一操作で、記号をbyte-exactに消費してからspace parserを実行する。spaceは`Parser<Unit>`に限定し、nullや不正carrierを暗黙の空白parserへfallbackしない。

C2では成功・失敗・Unicode・range・owner独立性、batch/v1共有planの一致、v2明示拒否を単一fixtureへ固定し、Darwin arm64 fresh LLVM AOTをpositive authority、Wasm full-providerをfail-close authorityとして実証する。
