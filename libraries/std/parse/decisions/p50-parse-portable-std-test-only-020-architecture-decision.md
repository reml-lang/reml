# P50 parse test-only 020 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

8 APIは既存direct-native routeとnative providerを維持し、genericを含む完全署名とownershipをauthoring contractへ昇格する。config v1/v2の互換checked failure、continuationの世代別一回移譲、feederの入力copy、finish/feeder-errorの一回終端を正準意味論として固定する。

## 意味論と所有権

- `config`の5上限は正数で、chunk、backtrack、tokenをretained window以下、windowを64 MiB以下にする。`config_v2`は正のwindow/pending/total、pending <= window、bounded diagnostic excerptを要求する。不正入力はnull carrierでfail-closeし、run時は`parse.stream.argument_invalid`へ正規化する。
- `continuation<T>` / `continuation_v2<T>`は対応世代の`NeedMore` outcomeをcall中borrowし、共有carrier全体で一度だけsession authorityをowned handleへ移譲する。terminal、世代違い、二重取得はnull carrierを返す。
- `feeder` / `feeder_bytes`は入力`Str` / `Bytes`をcall中borrowしてprivate bufferへcopyし、text/byte modeを保持する。返却`Feeder`はtyped-ARC shared ownerであり、元chunkから独立する。
- v1 `finish<T>`とv2 `feeder_error_v2<T>`は対応世代のContinuationをcall中borrowし、sessionを一度だけterminalへ遷移させる。世代違いは`argument_invalid`、終端済みsessionは`stale_continuation`のfailed outcomeへ閉じる。

## C2出口

正常・不正config、text/bytes feeder、continuation一回取得、finish/feeder-errorのstatus・世代・stale・owner収支をruntimeと単一Reml fixtureへ固定する。同じ8 API fixtureでfresh Darwin arm64 LLVM AOT成功とWasm full-provider fail-closeを証拠化する。
