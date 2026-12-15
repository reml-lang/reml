# P50 profile.media multi-layer-gap 003 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

判断日: 2026-09-12  
状態: C1 COMPLETE / implementation authorized

## 契約

```reml
pub fn finish(decoder: MediaDecoder)
  -> Result<List<MediaFrame>, MediaError> !{media}
```

`finish`は`MediaDecoder`をconsumeし、providerに残るframeを順序どおり全て含むowned listを返す。ABI ownership metadataはdecoderを`Owned`、Resultとそのframe graphを`Owned`とする。新しい型またはconstructorは追加しない。

## 終端と失敗

ABI境界は最終drainより前にdecoder ownerを一度だけowner mapから取り出す。したがって成功、codec failure、panic境界のどの結果も終端であり、decoder stateを一度だけ解放する。無効または既にconsume済みのhandleは`MediaErrorKind.Closed` / `profile.media.closed`を返す。失敗時に部分frameは公開しない。

決定的`reml.media.echo/1` providerは`decode`呼出をまたぐ部分入力をbufferしないため、正常な`finish`は空のowned frame listを返す。この挙動は実codecにbufferがないという一般契約ではない。

## ABIとavailability

`reml_profile_media_finish_v1`を既存`reml-profile-media@0.1.x` / `reml-profile-media-0.1-v1`へ加える。既存routeやcarrierを変更しないため後方互換な加算的拡張である。同期的でbufferを持たないconformance providerにはdeadline/cancellationを追加しない。

最初の昇格対象はfrontend、direct runtime、Darwin arm64 LLVM AOT、macOS conformance artifactである。JIT、interpreter、Linux、Windows、Wasm/WASI、AVFoundation、hardware codec、その他real providerへ結果を外挿しない。

## C2 exit

C2はspec、runtime-profile JSON、v3 contract、frontend activation、backend route、runtime consuming owner pathを同期し、正常drain、二重finish、stale handle、last-drop、AOT実行、Wasm fail-closeを検証する。
