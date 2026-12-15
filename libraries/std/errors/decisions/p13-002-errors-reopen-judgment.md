# P13-002 errors型 reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-05  
対象slice: `P13-002-errors`  
対象API: `MemoryError`、`UnsafeError`、`ValidationError`、`Diagnostic`、`DiagnosticBuilder`、`DiagnosticDomain`、`Hint`、`Severity`

## 結論

8型はすべてportable stdの公開型として維持するが、既存の`complete`判断はshape・owner・constructor・実行時carrierを証明していないためreopenする。`Diagnostic`を正準wire record、`DiagnosticBuilder`を一意所有の構築中resource、`Severity`と`DiagnosticDomain`をclosed sum、`Hint`を`String`の意味aliasとして確定する。3つのdomain errorはfrontend sentinelではなく、正準仕様と実providerを持つ公開error valueへ収束させる。

| 型 | 確定する公開分類 | 実装上の境界 |
| --- | --- | --- |
| `MemoryError` | domain error value | memory providerが生成する。kind・message・OS補助情報を正準章へ集約する |
| `UnsafeError` | domain error value | raw/unsafe providerが生成する。kind・message・locationを保持する |
| `ValidationError` | validation error value | code・messageを持つ共有validation失敗。DB migration固有実装を唯一の意味ownerにしない |
| `Diagnostic` | versioned public record | `docs/spec/2-1-std-errors.md`とdiagnostic schemaの公開情報を保持する。7 fieldの`GuardDiagnostic`は内部projectionであって同一shapeではない |
| `DiagnosticBuilder` | unique owned opaque builder | setterはbuilderを消費してownerを返し、`finish`はbuilderを消費してowned `Diagnostic`へ移す |
| `DiagnosticDomain` | closed sum | 正準14 variantをconstructor辺として持つ |
| `Hint` | `String`意味alias | `hint_text(String)`はallocation-freeな型正規化であり、runtime ABIも文字列carrierを使う |
| `Severity` | closed sum | `Error` / `Warning` / `Info` / `Hint`の4 variantをconstructor辺として持つ |

## Finding判断

### P13-EF01: 存在しないspecification owner

採用する。`docs/spec/2-9-std-errors.md`は存在せず、同番号は`std.net`である。3 error型の正本を`docs/spec/2-1-std-errors.md`へ追加し、contractのownerも同章へ変更する。domain章は利用箇所とdomain固有変換だけを記載する。

### P13-EF02: frontend-owned opaque error

採用する。frontend registryは型名・arityのownerであり、value layout ownerではない。`MemoryError`、`UnsafeError`、`ValidationError`の公開fieldを2-1へ固定し、runtime providerまたは共通Reml aggregateをownerにする。必要なkind/location型が公開署名閉包に存在しない場合は、無理に文字列へ縮退せずpost-freeze型追加を別差分として記録する。

### P13-EF03: Diagnosticの三重shape

採用する。v3の11 field recordもRust `GuardDiagnostic`の7 field structも、正準23 field recordを完全には表さない。正準型identityはversioned public recordだけに与える。`GuardDiagnostic`はcompiler/runtime内部のcompact projectionとして改名または明示変換を介し、公開`Diagnostic`のlayout ownerを名乗らない。field型閉包、nested owner、JSON schemaとの対応が揃うまで本findingをresolvedにしない。

### P13-EF04: closed enumのopaque投影

採用する。`Severity`と`DiagnosticDomain`をsum declarationへ変更し、variant・tag・pattern exhaustivenessをfrontendで検証する。constructorの論理API追加は既存母数へ黙って混入させず、`post-freeze-api-decisions.json`とrelease surface baselineの追補として扱う。LSP固有`DiagnosticSeverity`とは別型のまま変換境界を設ける。

### P13-EF05: Hintの型未定義

採用する。`hint_text`の現行signatureとruntime ABIは文字列をそのまま運ぶため、`Hint`を`String`の意味aliasとして仕様化する。`StructuredHint`とは別物であり、後者を`Hint`へ暗黙縮退させない。

### P13-EF06: checked handleのアドレス再利用

追加findingとして採用する。live pointer集合は即時のdouble finish、use-after-finish、double releaseを安全に拒否できるが、allocatorが同じアドレスを別builderへ再利用した後のstale pointerまでは識別できない。公開unique handleの安全性をv1 checked ABIが担うなら、世代付きIDまたは非再利用slot等へ収束し、解放→再割当→旧handle操作を拒否する。生ポインタABIを内部実装詳細に限定する場合も、その非保証を公開Reml型へ漏らさない境界を仕様化する。

### P13-EF07: unique owner検査の越境範囲

追加findingとして採用する。直接bindingに対する二重finish検出は局所回帰を閉じるが、alias、分岐、引数渡し、return越境を含む一般の一意所有を証明しない。`DiagnosticBuilder`を公開unique owned型としてcloseする前に、型システムまたは等価な所有権解析で必要ケースを拒否するか、公開API表現によってbuilderがその越境をできないことを証明する。

## 必須実装順

1. 2-1仕様へ3 error型、`Hint`、builder所有権、public/internal diagnostic境界を追記する。
2. `Diagnostic`完全shapeが参照する不足型と、error kind/location型を列挙し、post-freeze追加判断を作る。
3. authoring contractで3 error型のowner、`Hint` alias、closed enum、`Diagnostic` recordを表現する。
4. constructor論理辺とrelease surface baselineを追補し、全生成投影を更新する。
5. frontendで型arity、record field、constructor payload・網羅性、`Hint` alias同値性を試験する。
6. builderのunique owner、setter返却、finish消費、未finish drop、Diagnostic nested ownerをbackend/runtimeで試験する。
7. success・invalid・lifecycleのReml AOT smokeとtarget別availabilityを証跡化する。
8. checked handleのABAとunique owner越境を解消し、negative testの期待diagnostic code・成果物非公開・destructor回数をclosure evidenceのassertionへ固定する。

## 停止条件

- 正準`Diagnostic`のfieldを既存runtimeが持たないという理由で削らない。
- 不足するnamed typeを`Json`や`String`へ便宜的に潰さない。
- builderのraw `Box::into_raw`を通常のReml ARC値とみなさない。
- `Severity`とLSP `DiagnosticSeverity`を同じ公開型として二重計上しない。
- constructor追加を既存1,506論理API baselineへ根拠なく混入させない。
- live pointer集合だけでallocator再利用後のstale handle安全性まで証明したとみなさない。
- 直接bindingの局所検査だけで一般のunique owned型契約を満たしたとみなさない。

## 終了条件

- 7 findingが判断どおり実装され、queue上でresolvedになっている。
- 8対象型と追補依存型のspec・contract・frontend・backend/runtime ownerが一致する。
- `Diagnostic`の全公開fieldが型閉包とaggregate ownership closureを満たす。
- builderの正常finish、未finish drop、二重finish、finish後利用が実行証拠で固定される。
- allocator再利用後のstale handleと、alias・分岐・引数渡し・return越境後のbuilder利用が、公開契約に応じて拒否または表現不能である。
- closed enumのconstructor・tag・exhaustivenessと`Hint` aliasが試験される。
- closure evidence v2のG0〜G11、正式slice gate、対象APIの`complete / input-ready`が揃う。
