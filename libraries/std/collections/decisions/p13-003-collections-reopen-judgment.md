# P13-003 collections型 reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

作成日: 2026-09-05  
対象slice: `P13-003-collections`  
状態: 変更前判断承認済み

## 結論

8型を既存closeのまま機械的に完了させない。`List`と`Map`のpersistent carrier lifecycleはP05証拠を再利用し、iterator/collector領域の公開shape、trait identity、constructor、参照型、所有権はCF01〜CF10の判断どおり再整形する。C3入口で`Collector::Error`が要求する公開`IntoDiagnostic` trait自体の欠落と、method名`new`の予約語衝突を検出した。前者はerrors family所有のpost-freeze参照型として追加し、後者は正準名`create`へ変更する。判断は完了したため、以下の順序で仕様・contract・manifest変更へ進める。

## 変更前に確認した現状

| 型 | 現行台帳/contract | 仕様・runtime | 入口判断 |
| --- | --- | --- | --- |
| `CollectError` | 0引数opaque | 仕様は`OutOfMemory`/payload付き`DuplicateKey`、Rustは6-field errorと8種kind | reopen |
| `CollectOutcome<T>` | 1引数opaque | 仕様・Rustは`value`と`audit`を持つ | reopen |
| `Collector<T,C>` | 2引数opaque nominal type | 仕様・Rustはassociated `Error`と6 methodを持つtrait | reopen |
| `Generator<T>` | 1引数opaque | 仕様は3状態のresume、Rustはmutable stateから`Option<T>` | reopen |
| `Iter<T>` | 1引数opaque | self消費APIと共有`Arc<Mutex<...>>` cloneが併存 | ownership再判断 |
| `TryCollectError<I,C>` | 2引数opaque | Rust/仕様は`Item`/`Collector`/`Iter`のsum | reopen |
| `List<T>` | 1引数opaque persistent | P05でARC carrier・構造共有・dropを検証済み | close維持候補 |
| `Map<K,V>` | 2引数opaque persistent | P05でARC carrier・永続更新・順序・dropを検証済み | close維持候補 |

## finding別の判断課題

### CF01: Listのspec owner

authoring contractだけが存在しない`docs/spec/2-6-std-collections.md`を参照する。正本は統合後の`docs/spec/2-2-std-collections.md`である。意味変更とは分けて、生成元を直し投影と実在検査を通す。

### CF02: CollectOutcomeの公開shape

`value`は型引数`T`、`audit`は横断監査契約へ接続する必要がある。runtime内部`CollectorAuditTrail`をそのまま公開せず、既存中核`AuditEnvelope`への情報保存射影を第一候補とする。利用者がrecord literalで偽造できるか、operation生成専用recordとするかも同時に決める。

### CF03: Collectorのtrait identity

`Collector`は実行時carrierではなく、collection pipelineを拡張する公開traitである。nominal opaque型としての登録は、実装可能性とassociated typeを失う。contract schemaがtrait宣言を表せない場合はschema拡張を先に行い、通常型として偽装しない。

### CF04: TryCollectErrorのclosed sum

`Item(ItemError)`、`Collector(CollectorError)`、`Iter(...)`を公開constructorとして扱う。第三payloadを内部`IterError`のまま公開するか、安定した公開error型へ射影するかを決めるまでconstructorを追加しない。

### CF05: CollectErrorの語彙

仕様の`OutOfMemory`とRustの`MemoryError`を同義推定しない。duplicate key payload、capacity、encoding、iterator、order、capability、custom拡張を含む公開closed setと、`Diagnostic`への情報保存変換を確定する。公開recordのfieldと利用者構築権限もここで決める。

### CF06: Generator依存型

仕様にある`GeneratorState<T>`、`GeneratorError`、`GeneratorErrorKind`は現行候補manifestにない。追加する場合はpost-freeze correctionとし、`resume`の`Option<T>` providerを正準3状態へ収束する責務・target availabilityと同時に記録する。

### CF07: Iterの共有状態と論理move

高水準APIではadapter/terminalが`self`を消費する。Rust内部のcloneは同じ進行状態を共有するため、公開binding copyを許すなら一方の消費が他方へ観測される。公開ではunique stream ownerにするか、共有cursorとして明示するかを決める。P05のborrowed C ABIは公開ownershipの代用にしない。

### CF08: List/Mapのclose維持

P05-E01a/E01bでARC carrier、nested owner、永続更新、順序、last-dropを検証済みである。`List`/`Map`のopaque persistent identityは維持を第一候補とし、P13では型arity、構築不能性、provider×target、P05証拠への接続を追加する。`PersistentMap`は別物理型として重複登録せず、公開aliasにする場合だけ別名関係を記録する。

### CF09: `IntoDiagnostic`公開traitの欠落

`Collector::Error`、`std.errors.diagnostic.from_error`、IO・Path・Concurrency等の仕様は`IntoDiagnostic`を公開制約として参照するが、公開型surfaceとfrontend標準trait環境には宣言がない。制約を黙って削除せず、Remlの明示target型引数規約に従う`std.errors.IntoDiagnostic<T>`をerrors family所有の公開traitとして理由付きpost-freeze追補する。型boundの`Error: IntoDiagnostic`は`IntoDiagnostic<Error>`への短縮形である。公開methodは`fn into_diagnostic(self: T) -> Diagnostic`とし、runtime内部の同名Rust traitが返す`GuardDiagnostic`は既存の情報保存射影を通じて公開`Diagnostic`へ変換する。P13-002の既存8型closeは維持し、この追加参照型とtrait到達性をP13-003のclosure対象へ含める。

### CF10: `Collector.new`の予約語衝突

contract上のmethod名`new`はRemlの予約語であり、標準traitを正しく注入しても利用者の`impl Collector`をparseできない。公開正準methodを`create`へ変更し、`with_capacity`との役割を「既定容量で空collectorを作る」として仕様化する。`new`を通常の公開aliasとして登録せず、過去の草案綴りとしてmigration/referenceへ記録する。trait method IDも`Collector.create`へ同期し、Reml parse/typecheck試験で予約語衝突が0件であることを証明する。

## 承認済み公開モデル

- `CollectOutcome<T>`: `value: T`、`audit: AuditEnvelope`のoperation-generated readonly record。
- `Collector<T,C>`: associated `Error`と`create`を含む6 methodを持つ公開trait。runtime layoutを持つnominal型ではない。
- `TryCollectError<I,C>`: `Item(I)`、`Collector(C)`、`Iter(CollectError)`のclosed sum。
- `CollectError`: `kind`、`message`、`detail`、`audit`、`key`、`capability`のoperation-generated readonly record。
- `CollectErrorKind`: `OutOfMemory`、`CapacityOverflow`、`DuplicateKey`、`InvalidEncoding`、`IteratorFailure`、`UnstableOrder`、`CapabilityDenied`、`Custom`のclosed sum。
- `Generator<T>`: copy/clone不能なunique mutable state owner。`resume`は`GeneratorState<T>`を返す。
- `GeneratorState<T>`: `Yielded(T)`、`Complete`、`Failed(GeneratorError)`のclosed sum。
- `GeneratorError`: `kind: GeneratorErrorKind`、`message: String`のoperation-generated readonly record。
- `GeneratorErrorKind`: `InvalidResume`、`AlreadyCompleted`、`RuntimeViolation`、`UnsafeGeneratorState`のclosed sum。
- `Iter<T>`: copy/clone不能なunique cursor owner。Rustの共有cloneは公開意味論へ露出しない。
- `List<T>` / `Map<K,V>`: P05で検証済みのopaque persistent ARC identityを維持する。
- `IntoDiagnostic<T>`: errors familyが所有する公開trait。`into_diagnostic(self: T) -> Diagnostic`を持ち、runtime carrierは持たない。

## 必須実装順

1. CF01のspec ownerを意味変更なしで修正する。
2. CF02〜CF06・CF09・CF10の公開shape・trait・constructor・参照型・構文到達性を決定し、必要ならpost-freeze correctionを作る。
3. authoring contractと生成投影を更新する。
4. frontendでfield access、trait利用、constructor payload・網羅性、型arityを試験する。
5. Iter/Generatorのalias、move、short-circuit、dropとprovider availabilityを実証する。
6. P05のList/Map lifecycle証拠を再検証し、8型のprovider×target matrixへ統合する。
7. failure/lifecycle assertion付きG0〜G11 closure evidenceと正式gateをPASSさせる。

## 停止条件

- `Collector`をcontract都合でopaque nominal型のままcloseしない。
- `IntoDiagnostic`を未宣言の文字列制約またはruntime内部Rust traitだけで満たしたとみなさない。
- 予約語`new`を公開method名のまま残し、parserを迂回したAST試験だけでtrait到達性を証明しない。
- `CollectOutcome.audit`を型未確定のまま`Json`へ潰さない。
- `TryCollectError::Iter`のpayloadを根拠なく`String`へ縮退しない。
- `OutOfMemory`と`MemoryError`、公開`IterError`とruntime内部errorを同義推定しない。
- P05で閉じたList/Map lifecycleを再実装しない。差分がなければ証拠を再利用する。
- macOS/nativeの実測をJIT、WASI、Linux、Windowsへ外挿しない。

HTMLはCodexアプリ内ブラウザで開いていない。
