# P13-028 System capability・stage・audit 8型 separate reopen judgment

現在の対応範囲は仕様・API 参照資料を優先します。

## 判断

P13-028は既存closeをそのまま承認しない。変更前監査で検出したSY01〜SY09に限りseparate reopenし、公開型と内部service/transport carrierを分離して仕様・contract・frontend・runtime・backendを同期する。旧名削除、対象外system型の再設計、未監査targetの自動昇格は行わない。

| ID | 判断 |
|---|---|
| SY01 | 8型を型意味論authoringへ追加し、generic arity 0、authority、owner、backend lowering statusを機械保持する。 |
| SY02 | `CapabilityRegistry`は仕様どおり15-fieldのoperation-generated nominal readonly snapshotとする。`runtime/src/capability/registry.rs`のprocess-global mutable registry serviceは内部ownerとして維持し、公開snapshot adapterと混同しない。 |
| SY03 | `Stage`は独立opaque型にせず`StageId`へのsemantic-transparent compatibility aliasとする。`Stage::Stable`等は`StageId`と同じconstructor identityへ解決する。 |
| SY04 | `StageId`の公開closed sumは`Experimental=0`、`Beta=1`、`Stable=2`の3 caseに固定する。Rust runtimeの`Alpha`は内部compatibility値として保持するが公開constructorへ昇格しない。 |
| SY05 | `SourceSpan`は利用者構築可能なreadonly 2-field recordを維持する。runtimeの`CapabilityContractSpan`へ渡す際はInt→u32を検証し、負値・範囲外・`end < start`を黙ってclampせずstable failureにする。 |
| SY06 | `AuditContext`は`domain`、`subject`、`sink`、`metadata`を読めるoperation-generated nominal readonly recordとする。`new_context`だけが有効sink ownerを構築し、raw literalは拒否する。 |
| SY07 | `AuditEnvelope`は利用者構築可能readonly 4-field recordとし、`audit_id: Option<Uuid>`、`capability: Option<CapabilityId>`のnamed identityを保持する。RustのString/JSON carrierとの変換は検証付きadapterで行い、Map/Jsonのnested ownerをgeneric ARCへ接続する。 |
| SY08 | 公開`AuditEvent`は14 unit variant＋`Custom(Str)`の15-case closed sumとする。`AuditEventKind`をprovider表現、現行Rust `AuditEvent` transport recordを内部ログcarrierとして明示的に分離し、15 constructorをpost-freeze correctionとして追加する。 |
| SY09 | E2でalias/record/sum/nominal authorityの正負例、E3でsnapshot/adapter/nested owner/failure cleanup、E4でmacOS aarch64 AOT・stable unsupported・Wasm fail-closed・JIT/Linux/Windows非昇格を固定する。 |
| SY10 | `CapabilityRegistry`が参照する15 typed capability型は相互に異なるarity 0のopaque runtime handleとしてpost-freeze追補する。旧`Int` aliasは非規範carrier略記、後半のfunction-table recordはplugin/provider実装契約とし、利用者のraw Int・record literal構築を認めない。`ActorRuntimeCapability`→Rust `ActorCapability`、`SyscallCapability`→`SystemCapability`、`RealTimeCapability`→`RealtimeCapability`の3 spelling adapterを明示し、残る12型は同名runtime ownerへ接続する。 |

## checkpoint

| checkpoint | 内容 |
|---|---|
| E1 | 仕様、system declaration/audit contract、15 constructor correction、型意味論、layout owner |
| E2 | frontend alias identity、record構築・readonly射影、nominal構築拒否、closed constructor |
| E3 | runtime snapshot/adapter、Stage境界、audit nested owner、backend lifecycle、failure cleanup |
| E4 | Reml macOS aarch64 AOT、未接続operationのstable diagnostic、Wasm・未監査target境界 |
| E5 | 再生成、進捗台帳、正式G0〜G11、8主対象型とcorrectionの`complete / input-ready` |

## 非対象

- Rust runtimeの`Alpha`値や既存内部`AuditEvent` carrierを破壊的に削除しない。
- P13-029以後のsystem型・constructorを先取りしない。
- `CapabilityRegistry`の公開fieldを解決する15依存型以外をSY10 correctionへ混入させない。
- capability operationの全機能実装を型closureの証拠に偽装しない。
- JIT、Linux、Windows、Wasmを実測なしにsupportedへ昇格しない。
