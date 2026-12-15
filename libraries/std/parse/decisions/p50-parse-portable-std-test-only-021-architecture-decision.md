# P50 parse test-only 021 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

8 APIは既存direct-native routeとnative providerを維持し、genericを含む完全署名とownershipをauthoring contractへ昇格する。resumeの世代別継続利用とtext/byte mode、finish_v2の一回終端、metricsの`-1` sentinel、restの独立owned copyを正準意味論として固定する。

## 意味論と所有権

- `resume<T>` / `resume_bytes<T>`はv1、`resume_v2<T>` / `resume_bytes_v2<T>`はv2 Continuationをcall中borrowする。text sessionは`Str`、byte sessionは`Bytes`だけを受理し、mode違いはsessionを消費せず`input_mode_mismatch`へ閉じる。chunkはprivate bufferへcopyする。
- resumeが`NeedMore`またはv2 `Backpressure`を返す間は同じ一意Continuationを再利用できる。terminal後は`stale_continuation`、世代違いは`argument_invalid`のfailed outcomeにする。
- `finish_v2<T>`はv2 sessionを一回だけterminalへ遷移させる。v1 handle、stale、二重終端をfail-closeし、retained stateを回収する。
- `received_bytes_v2<T>` / `reclaimed_bytes_v2<T>`はoutcomeをborrowして非負copy `Int`を返す。invalid・v1・overflowは`-1`であり、valid zeroと区別する。
- `rest_v2<T>`はv2 outcomeをborrowし、early completion suffixを新規owned `Bytes`へcopyする。validでrestなしは空Bytes、invalid・v1はnull carrierとし、返却値はoutcome解放後も生存する。

## C2出口

text/bytes、v1/v2、NeedMore/Backpressure/terminal、mode/version/stale、finish_v2、metrics sentinel、owned restをruntimeと単一Reml fixtureへ固定する。同じ8 API fixtureでfresh Darwin arm64 LLVM AOT成功とWasm full-provider fail-closeを証拠化する。
