# P50 profile.gui / profile.media multi-layer-gap 002 architecture decision

現在の対応範囲は仕様・API 参照資料を優先します。

## 結論

GUI 5 APIは既存`reml-profile-gui@0.1.x` / `reml-profile-gui-0.1-v1`の後方互換拡張にする。media 3 APIは`reml-profile-media@0.1.x` / `reml-profile-media-0.1-v1`を独立artifactとして新設する。両namespaceをcoreへ暗黙登録せず、片方の解決を他方のavailabilityとして扱わない。

## 署名補正

```reml
pub fn window(application: Application, options: WindowOptions)
  -> Result<Window, GuiError> !{gui}
pub fn events(application: Application)
  -> Result<EventStream<GuiEvent>, GuiError> !{gui}
pub fn dispatch(application: Application, event: GuiEvent)
  -> Result<(), GuiError> !{gui}
pub fn notify(application: Application, notification: Notification)
  -> Result<(), GuiError> !{gui}
pub fn close(application: Application) -> Result<(), GuiError> !{gui}

pub fn decoders(format: MediaFormat)
  -> Result<List<MediaDecoderInfo>, MediaError> !{media}
pub fn decoder(format: MediaFormat, options: DecoderOptions)
  -> Result<MediaDecoder, MediaError> !{media}
pub fn decode(decoder: MediaDecoder, input: Bytes)
  -> Result<List<MediaFrame>, MediaError> !{media}
```

`window`、`dispatch`、`decode`の第1引数はownership metadataでmutable borrow、`events`と`notify`はborrowを表す。source型へ`&` / `&mut`を埋め込まない。`close`だけがApplicationをconsumeする。`events`はwrong-thread、closed、stream重複、provider failureを型付きに保つためResultへ補正する。`decoders`もprovider不在・unsupported・unavailable・deniedと「利用可能だが該当decoderなし」を区別するためResultへ補正する。既定引数は現行contractで表現せず、DecoderOptionsを明示する。

## 型とconstructor

GUI artifactへ`WindowOptions`、`EventStream<T>`、`GuiEvent`、`Notification`を追加する。`GuiEvent`は`Wake`、`CloseRequested`、`RedrawRequested`のtag 0..2を持つ。`EventStream<T>`はcopy不能なopaque child resourceで、Application lease、FIFO、容量256、単一active stream、終端closeを持つ。

media artifactへ`MediaFormat`、`MediaDecoderInfo`、`DecoderOptions`、`MediaDecoder`、`MediaError`、`MediaErrorKind`、`MediaFrame`を追加する。`MediaErrorKind`は`ProviderMissing`、`Unsupported`、`Unavailable`、`Denied`、`InvalidFormat`、`InvalidOptions`、`InvalidInput`、`LimitExceeded`、`Closed`、`ProviderFailure`のtag 0..9である。

## 状態・上限・provider

- Applicationは作成threadに固定し、windowとevent streamの親leaseを所有する。closeは成功・失敗の双方でconsumeし、子をterminalにする。
- dispatchはlive mutable borrow中だけFIFOへeventを追加し、容量超過を`LimitExceeded`にする。notifyはApplicationをconsumeせず、権限拒否を`Denied`として保つ。
- MediaDecoderはcopy不能なunique resourceで、decodeは呼出中だけmutable borrowする。失敗時に入力や部分frameを残さず、成功frameはdecoderから独立したowned recordにする。
- 初期conformance codecは`reml.media.echo/1`のみで、入力最大1 MiB、1回最大16 frame、1 frame最大16 MiBとする。
- conformance providerは実window、system event、AppKit notification、AVFoundation、hardware codecの存在や権限を証明しない。他targetとreal OS providerへ結果を外挿しない。
