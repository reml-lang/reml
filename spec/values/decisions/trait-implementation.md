# RTIP-G1 contract decisions

現在の対応範囲は仕様・API 参照資料を優先します。

承認日時: `2026-08-28 16:55 JST`  
対象release: `Practical Static Traits v1`  
状態: `D001〜D011 approved`

## D001 semantic `Self`

`Self`はすべてのtrait goalが持つsemantic fieldとし、sourceの明示trait argumentから分離する。

```text
trait Show<T>
impl Show<i64> for UserId

Goal {
  trait = Show,
  explicit_args = [i64],
  self = UserId
}
```

v1ではsource-level `Self` keywordを追加しない。既存の`trait Show<T>`構文とmethod parameter内の明示型を維持し、ASTからcanonical IRへloweringするときだけ`Self`を追加する。trait identity、goal key、impl head、projection、diagnostic、artifactは同じ分離modelを使う。`Self`を末尾の暗黙trait argumentとして文字列keyへ連結する実装は禁止する。

Acceptance: E004〜E010、E014、E016、E022のgoal JSONが`self_type`と`explicit_arguments`を別fieldで持つ。

## D002 inherent impl ownership

inherent implはalias展開後のoutermost constructorがcurrent packageで定義されたnominal typeまたはnewtypeの場合だけ許可する。

| target | result |
| --- | --- |
| current packageの`type Local = ...` | allow |
| current packageの`type Local = new ...` | allow |
| `type alias Alias = Local` | reject alias target; canonical owner `Local`へのimplへ書き換えるhelp |
| primitive / structural record | reject |
| dependencyのnominal type | reject |
| `Foreign<Local>` | reject; outer constructor is foreign |

診断は`typeclass.inherent.owner_not_local`とし、target canonical type、outer constructor、definition package、alias chainをextensionへ持つ。E002 positive、E003 negativeをowner fixtureとする。

## D003 generic overlap and specialization

specialization、priority、source-order tie breakは採用しない。二つのimpl headをfresh変数でinstantiateし、両方を満たすsubstitutionが一つでも存在し、where requirementsの同時充足が不可能と証明できない場合はoverlapとする。

```reml
impl<T> Show<T> for T
impl Show<i64> for i64
// overlap: T = i64
```

negative reasoningはv1にないため、互いに排他的と証明できないwhere clauseを「たぶん別」として受理しない。diagnostic `typeclass.impl.overlap`はintersection substitution、両impl provenance、未証明requirementを持つ。E009/E019を中心に検証する。

## D004 package orphan and covered parameters

implを`impl<P...> Trait<T1...Tn> for T0`とし、orphan入力順を`[T0, T1, ..., Tn]`とする。

1. trait definition packageがcurrentなら許可する。
2. foreign traitの場合、alias展開後にoutermost constructorがlocal nominal/newtypeである最初の入力`Ti`が必要である。
3. `T0...T(i-1)`にuncovered generic parameterがあれば拒否する。
4. `Ti`のlocal outer constructor配下のparameterはcoveredとする。
5. foreign constructor配下にlocal typeがnestedしていても、その入力はlocalとはみなさない。
6. Reml v1はfundamental type例外を持たない。

| impl shape | result | reason |
| --- | --- | --- |
| `impl<T> Foreign<T> for Local<T>` | allow | first input has local outer constructor; T is covered |
| `impl<T> Foreign<Local<T>> for T` | reject | uncovered T appears before first local input |
| `impl Foreign<i64> for Local` | allow | local Self |
| `impl Foreign<Local> for ForeignBox<Local>` | allow | 明示型引数の `Local` が最初のローカル入力で、先行入力に未被覆の型変数がない |
| `impl<T> Foreign<Local> for ForeignBox<T>` | reject | ローカル入力より前に未被覆の `T` がある |
| `impl LocalTrait<T> for Foreign<T>` | allow | trait is local |

package identityはmanifestのcanonical package ID（name、resolved version、source identity）を使い、module名だけでlocalityを判定しない。E011/E012をG4で実package graphへ昇格する。

## D005 witness and artifact ABI

logical witness schemaを`reml.trait-witness/1`、package environment schemaを`reml.trait-environment/3`、solver policyを`reml.trait-solver/1`とする。`/3`はG4の構造化impl headに、associated const/typeの構造contractとimpl valueを追加する。`/1`と`/2`はcurrent item contractをlosslessに復元できないため自動migrationしない。

### D005 amendment（2026-08-28 / G4 structural impl head）

初版`reml.trait-environment/1`はimpl headを表示文字列としてしか保持せず、package coherenceがその文字列を独自に再parseする余地を残していた。第四次計画レビューでこれは実用性上のP0と判定したため、G1をこの項目に限ってreopenし、次を承認する。

- `/2`は`[Self, explicit trait arguments...]`を`generic / constructor / structural`の再帰patternとして必須保持する。
- nominal constructorはresolved package provenanceを含む`TypeConstructorIdentity`を保持する。
- overlap、orphan、cache / semver hashは同じstructural patternをconsumeし、表示文字列を意味判定へ使わない。
- `/1`からpackage provenanceをlosslessに復元できないため、自動migrationを行わずschema mismatchでfail-closeする。
- witness ABIとsolver policyは変更しない。

承認記録は`rtip-g1-contract-amendment-20260828.md`とする。

```text
Witness {
  schema,
  trait_identity,
  impl_identity,
  self_type,
  explicit_args,
  substitution,
  method_slots,
  const_slots,
  associated_type_slots,
  nested_witnesses
}
```

- slot IDはtrait identity + item kind + stable item nameから生成し、source ordinalはlayout identityから分離した表示provenanceとしてだけ保持する。item名の重複はconformanceで拒否し、宣言の並べ替えだけでABIやartifact hashを変えない。
- impl source順、candidate列挙順、integer tagをidentityにしない。
- default item slotは選択された実体（trait defaultまたはoverride）を明示する。
- nested witnessはrequirement ordinalとcanonical goal keyで並べる。
- artifact encodingはfield名を持つversioned JSON carrierを正準test oracleとし、binary cacheは同じlogical hashを持つ。
- unknown major schemaは`typeclass.artifact.schema_mismatch`で拒否し、local再解決やlegacy tag推測へfallbackしない。

MIRとLLVMは物理layoutが異なってもlogical witness hashを共有する。E006/E020/E023/E024で検証する。

## D006 associated type projection

正準source構文は`<Type as Trait<Args...>>::Assoc`とする。短縮`Type::Assoc`、`Trait::Assoc`はv1で受理しない。宣言と実装は既存carrierを次の形へ確定する。

```reml
trait Iterator<T> {
  type Item: Eq<Item>;
  fn next(iter: T) -> Option<<T as Iterator<T>>::Item>;
}

impl Iterator<Counter> for Counter {
  type Item = i64;
  fn next(iter: Counter) -> Option<i64> = None
}
```

```text
AssociatedTypeDecl ::= "type" Ident [":" TraitRef { "," TraitRef }] ["=" Type] [";"]
AssociatedTypeImpl ::= "type" Ident "=" Type [";"]
ProjectionType ::= "<" Type "as" TraitRef ">" "::" Ident
```

associated type declaration自身のbound内では、同じtraitのassociated item名をunqualified type variableとして解決する。impl側は宣言済みitem名だけを定義でき、extra、duplicate、missingをfunction/constと同じconformance phaseで拒否する。内部形は次とする。

```text
Projection {
  self_type,
  trait_identity,
  explicit_args,
  associated_item_id
}
```

projectionはalias展開後にcanonicalizeし、選択witnessのassociated type slotからnormalizeする。defaultはimplに定義がない場合だけ使い、boundはnormalization後の型へ新しいgoalとして課す。missing、ambiguous、cycle、resource limitを別診断にする。GAT、higher-ranked projectionはv1非目標。E014/E015/E022を用いる。

## D007 supertrait syntax and lowering

表面構文はcolon formを正準とする。

```reml
trait Ord<T>: Eq<T>, Show<T> where T: Hash {
  fn compare(left: T, right: T) -> i64;
}
```

colon listとtrait-level `where`は、宣言順を保持した同じ`supertrait_requirements` IRへloweringする。重複goalはcanonical keyで一つにし、異なるsource spanをprovenance listとして残す。impl conformance時にすべてのparent witnessを要求し、method lookupでは推移closureを使う。declaration graphのcycleは`typeclass.supertrait.cycle`で拒否する。E016をpositive/negative bundleへ昇格する。

## D008 trait object boundary

trait object、existential package、dynamic dispatch、upcastはStatic Traits v1からdeferする。`dyn Trait`相当の構文を予約・受理せず、static goalに型を偽装しない。G6でfat pointer、vtable、effect、ownership、FFI、object safetyを扱うRFC evidenceを作り、別ABI gateを持つ後続計画を判断する。deferはassociated function/const/typeやsupertraitのstatic実装を削る理由にしない。

## D009 solver termination and fuel

correctnessはwall-clock timeoutに依存させず、決定的なcanonical resource accountingでfail-closeする。

| limit | v1 default |
| --- | ---: |
| active proof depth per root | 64 |
| candidate unifications per root | 4,096 |
| canonical goals per root | 16,384 |
| fuel units per root | 131,072 |
| canonical goals per module | 262,144 |
| total fuel per module | 2,097,152 |

fuel costはcandidate assembly `1`、head unification `2`、nested goal creation `4`、projection normalization step `8`とし、成功/失敗で同じ操作へ同じcostを課す。

- active stack上の同一canonical goal再訪は`typeclass.solver.cycle`。
- 同一trait familyでancestorより型構造がstrictly成長し続け、ancestorをsubtermとして含む場合は`typeclass.solver.overflow`。
- depth/candidate/goal/fuel上限は`typeclass.solver.resource_limit`。
- いずれもmissing implへ変換せず、partial witnessやMIRを公開しない。
- limit値とcost tableはsolver policy versionへ含め、CLI/configからrelease buildで無制限化できない。

E010とbounded randomized corpusで決定性を検証する。

## D010 performance and incremental budget

G0値は同じhost/toolchainで、focused 28 test `8.46s`（command real `9.89s`）、E020 frontend median `0.24s`である。G3/G4 gateでは同一hostの5回測定medianを使い、次をすべて満たす。

| metric | absolute ceiling | relative ceiling |
| --- | ---: | ---: |
| focused 28 regression command | 15.0s | G0 realの125% |
| small single-module frontend | 0.50s | G0 medianの125% |
| 1,000 visible impl / 100 root goals check | 2.0s | first canonical-solver baselineの125% |
| 10,000 visible impl environment build | 5.0s | first G4 baselineの125% |
| 10,000 impl corpus peak RSS | 768 MiB | first G4 baselineの125% |

absoluteとrelativeの**両方**を満たす。測定環境差でrelative比較が無効なCI shardではabsolute ceilingだけをrelease blockerとして使い、同一host nightlyでrelative gateを必ず実行する。

incremental budget:

- impl bodyだけの変更はimpl ownerとcodegen dependentだけをinvalidateし、trait selection cacheをinvalidateしない。
- impl head/where/associated item変更はそのimpl set fingerprintとreverse proof dependentsをinvalidateする。
- unrelated package/module invalidationは0件。
- single impl head edit後のincremental wall timeは同じgraphのclean build medianの35%以下。
- telemetry欠測、0件への丸め、cache全消去で正しさを代替したrunはpassにしない。

corpus generator seed、host descriptor、warm/cold cache、sample数、p50/p95、candidate/depth/fuel/cache hitをEvidenceへ保存する。

## D011 public impl set semver

public impl setをversioned APIとして差分化する。

| change | default classification |
| --- | --- |
| impl deletion / head narrowing / where strengthening | breaking / major |
| impl head broadening、generic blanket impl追加 | breaking / major |
| orphan policy、solver policy、witness ABI major変更 | breaking / major |
| associated item slotの追加・削除・型変更 | breaking / major |
| method bodyだけの意味互換修正 | patch candidate |
| closed local domainへのnon-overlapping concrete impl追加 | minor candidate after compatibility graph pass |

`closed local domain`はtraitがlocal、またはSelfのouter constructorがlocalで、headにuncovered parameterがなく、supported compatibility graph全体でintersectionが0件であることをいう。これを証明できないpublic impl追加は`potentially_breaking`とし、stable channelではmajor versionを要求する。prerelease/internal packageは警告付きで継続できるが、stable semver compatibleとは表示しない。stable releaseで判定を迂回するwaiverは設けない。

reportはadded/removed/changed head、intersection witness、affected package、orphan/solver/witness policy versionを持つ。単一packageのsource checkだけでnon-breakingと判定しない。E013/E020/E024とdiamond/multi-version graphで検証する。

## Cross-decision invariants

- identity、coherence、projection、witness、diagnosticで別々の`Self`表現を作らない。
- overlapとorphanはpackage merge後の同じcanonical type modelを使う。
- solver resource failureからlegacy resolver、source order、tag 0へfallbackしない。
- associated item slot変更はartifact fingerprintとsemver reportの双方へ反映する。
- performanceのためにcandidateを黙って切り捨てず、上限超過をstructured failureにする。
- dynamic dispatch deferをstatic associated item削減の根拠にしない。
