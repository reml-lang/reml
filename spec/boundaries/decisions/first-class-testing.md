# P0 契約固定・移行判断

現在の対応範囲は仕様・API 参照資料を優先します。

- 確定日: 2026-09-18
- 状態: accepted
- 対象: P1 以降が互換判断を推測せず実装できる最小契約

## 1. 字句と移行

この節は2026-09-18時点の判断を記録する。現在の字句・識別子の規則には、2026-12-03に採用したD18と現行の言語仕様を適用する。 D18 [第一級test宣言](../tests.md#b01-第一級test宣言)

`test`、`expect`、`require` は予約語にする。repository 内 `.reml` inventory は単純出現が
それぞれ 319 / 47 / 0 件、宣言bindingとしての衝突は `fn test` と `fn expect` の2件で
あった。両fixtureは P0 で `run_test` / `expect_named` へ移行した。

record field label、named argument label、`.` 後のmember / module path segmentはbinding
identifierではないため、`expect:`、`std.tools.test`、将来の
`profile.host.capability.require` を引き続き許可する。binding位置で旧名を使用した場合は
自動rewriteせず `language.keyword.reserved_test`、
`language.keyword.reserved_expect`、`language.keyword.reserved_require` を返す。現行に
edition selectorがないため、edition分岐は導入しない。

## 2. 宣言・型・可視性

正準形は `Attribute* test LowerIdent StringLiteral? TestBlock`。identifierは必須、文字列は
任意の表示名でidentityへ含めない。top-levelだけで受理し、`pub`、generic parameter、
nested declarationをそれぞれ `language.test.invalid_visibility`、
`language.test.generics_unsupported`、`language.test.invalid_scope` で拒否する。

本体の終了型は `Unit` または `Result<Unit, TestFailure>` のみ。`TestFailure` はpreludeへの
無条件注入ではなく `std.testing.TestFailure` のcanonical identityへ名前解決する。利用者が
同名型を宣言しても一致しない。不正終了型は `language.test.invalid_return_type` とする。
same-module private itemへはaccessでき、test宣言自身はexport tableへ入らない。

`reml check` はtest本体を常に検査する。通常profileのproduction MIR / object / binaryから
test本体とharnessを除外し、test profileだけがhidden harnessを生成する。

## 3. stable ID・path・harness

package sourceでは既存 `PackageIdentity::canonical_id()`、すなわち
`name@resolved_version#source_identity:checksum_sha256` をpackage identityとする。IDは
`<package-id>::<module-path>::<test-identifier>`。

standalone sourceでは、workspace rootを最長一致するproject root、なければ明示CLI
workspace rootとし、symlink解決後のroot相対UTF-8 pathを `/` 区切り、`.` 除去、`..` 拒否、
Unicode NFCで正規化する。IDは
`workspace::<normalized-relative-path>::<test-identifier>`。case-insensitive filesystemでも
caseは保持し、同一実体へ正規化される別綴りはduplicateとして拒否する。

test profileのsymbolは `__reml_test_<digest>`。`digest` はstable test IDのUTF-8 bytesに
対するSHA-256先頭128 bitを小文字hex 32桁で表す。symbolはprivate、zero-argument、C ABIへ
公開せず、compiler/runtime間のversioned internal test harness ABIを使う。digest衝突は
`language.test.duplicate_id` とし、suffixで回復しない。

## 4. 属性

| 属性 | shape | multiplicity | 意味 |
| --- | --- | --- | --- |
| `@tag` | positional 1..N non-empty string | Repeatable | 全値を入力順で平坦化し、重複は `language.test.attribute_invalid` |
| `@timeout` | positional 1 duration string | Single | ASCII `<positive integer>ms|s|m`、0とoverflowを拒否 |
| `@ignore` | named required `reason: non_empty_string` | Single | 明示選択でも既定skip、`--ignored`でだけ実行 |
| `@serial` | named required `reason: non_empty_string` | Single | 同一runner内の他testと並行実行しない |
| `@requires_capability` | named required `id`, `stage` | Repeatable | 既存capability契約。test targetでもAND |
| `@cfg` | 既存shape | Repeatable | discovery前にprune |

## 5. 実行・互換期間

第一級test laneの既定profileは `deterministic`。ambient filesystem、network、process、FFI、
wall clock、OS entropyはgrantなしで拒否する。source-`main` smokeは `--compat-main` でのみ
選べる互換laneへP3で移し、v2 writerがstableになってから2 minor releaseの間維持する。
event/report v1 readerもv2 writer公開後2 minor release維持する。

snapshot updateは `CI` が存在する環境で無条件に拒否する。旧
`REML_ALLOW_SNAPSHOT_UPDATE=1` はauthorityではなく、設定されていても拒否する。

## 6. P0 drift disposition

| ID | drift | disposition |
| --- | --- | --- |
| P0-D01 | report producerの`options.environment`をv1 schemaが拒否 | schemaへ明示環境mapを追加しfixture化 |
| P0-D02 | CI snapshot updateを環境変数で迂回可能 | 実装を無条件拒否へ統一 |
| P0-D03 | guideが未実装`test "name"`をcurrent例として掲載 | future構文注記へ置換 |
| P0-D04 | keyword binding衝突2件 | fixture名を明示rename |

未分類driftはない。P1以降の未実装機能はdriftではなく本計画の作業項目として追跡する。
