# Networkとデータ交換

本巻では、V10で学んだ未完了の仕事、時間制限、流量制御を、送信側と受信側が別々に動く外部境界へ広げます。送信処理が成功を返しても、相手が受信し、処理を完了したとは限りません。値、バイト列、通信単位、要求、取引という境界を一段ずつ分け、どこまで観測できたかを追います。

コード例は、設計上の契約、公開経路での型検査、公開MIRでの実行、限定された固定パイプライン、runtime責任層のテストを区別して読みます。一つの段階の成功を、未確認の実行エンジンや外部サービスまで一般化しません。各章では正常な応答だけでなく、時間切れ、応答消失、重複送信、途中まで進んだ失敗も扱い、次に確かめる状態を考えます。

## はじめに

「別の計算機にある関数を呼び、戻り値を受け取る」と考えると、ネットワーク処理は簡単に見えます。しかし、その見方では途中で接続が切れたときに何が起きたかを説明できません。同じ実行主体の中にある関数なら、呼び出し元と呼び出し先は同じ処理の流れを共有し、返却時点を観測できます。ネットワークでは、送信側、通信路、受信側が別々の時計で進み、別々の場所で失敗します。

たとえば、送信側が要求を書き終えた直後に接続が切れたとします。相手が一文字も受け取っていないかもしれません。要求全体を受け取ったものの、まだ処理していないかもしれません。処理を確定した後で、応答だけが失われた可能性もあります。送信側から見える「時間切れ」という一つの結果だけでは、この三つを区別できません。再送してよいか、状態を照会すべきか、人の判断を待つべきかは、相手側でどこまで進んだかによって変わります。

### 値から相手の処理結果までを一段ずつ追う

本巻ではV10で学んだタスク、時間切れ、流量制御を外部境界へ広げます。まず、プログラム内の値を転送可能なバイト列へ写します。次に、連続したバイト列から一件の通信単位を復元します。その通信単位を要求や応答として解釈し、最後に相手の業務処理や保存処理がどこまで進んだかを確認します。

この順序を飛ばすと、異なる失敗が一つに見えてしまいます。JSONとして読めたことは、必須項目や値の範囲が正しいことを意味しません。TCPへの書き込み成功は、一件のメッセージが相手へ届いたことを意味しません。HTTPの成功応答も、保存先を含むすべての外部状態が意図どおりになったことを自動では証明しません。各境界で「入力は何か」「何を検査したか」「何を観測したか」「まだ何を保証しないか」を分けます。

URL、HTTP、TCP、UDP、JSON、schema、再試行、冪等性、transactionは、この境界を説明するために順番に扱います。ここでいうprotocolは、単なる「通信方式」ではありません。メッセージの形、許される順序、成功と失敗の分類、再送の条件、会話の終了条件を、通信する双方が共有する契約です。型定義だけでなく、状態の移り方と失敗時の判断も契約に含めます。

### 継続教材で境界をつなぐ

継続教材は、同時に保持する仕事の数に上限を設けた`session pipeline`です。V09までに扱ったローカルファイルから報告を作り、V10で学んだ容量制限のある処理を通して、遠隔の収集サービスへ送ります。収集側はschemaの版を検査し、受理できる報告だけを保存します。

この教材には、ネットワーク利用能力、処理期限、本文サイズの上限を持たせます。応答が失われた場合は、同じ`idempotency key`（同一操作を識別するキー）を使って結果を照会するか要求を再送し、同じ報告を二重に確定しない契約を考えます。ただし、キーを付けるだけで冪等になるわけではありません。収集側がキーと要求内容と結果を保存し、同じキーに対して異なる内容が来た場合に拒否する必要があります。

データ構造の変更も通信処理に直接混ぜません。domain model（業務上の値）とstorage schema（保存形式）の間に移行処理を置き、backup、verify、rollbackを別々の段階として扱います。バックアップを作ったこと、変換後を検査したこと、切り戻しを実行したことは、それぞれ別の証拠です。「移行に成功した」という一語にまとめず、どの入力から何を観測したかを残します。

### 現行実装では証拠の段階を分ける

現行Remlでは、ソースコードに書けることと、公開実行経路で主処理まで走ることの間に差があります。この差を曖昧にすると、読者は設計例をそのまま実運用できる例だと誤解してしまいます。本巻では、次の証拠を区別します。

- 設計契約: 望ましい型、効果、失敗、資源の生存期間を説明したもの
- 公開検査: 公開CLIから構文解析と型検査、必要な場合はテスト収集まで通したもの
- 公開MIR実行: 公開経路から中間表現を評価し、主処理と終了値を観測したもの
- 固定パイプライン: 対象と入力を限定した専用経路でnative実行まで確認したもの
- runtime責任層テスト: URLやsocketなど、実行時ライブラリが所有する処理を直接確認したもの

副作用を持たないwire envelope（転送用の外包み）、再試行判断、transaction状態に加え、URL、JSON、空field schemaとmigration planの選定sliceは公開MIRで実行できます。一方、HTTPとhost socketは公開MIRではoperation単位の`execution.mir.operation_unsupported`として停止します。APIの存在、engine別の実行可否、native runtimeの限定証拠を分けて読みます。

別の固定パイプラインでは、URLの往復変換、HTTP GET/POST、TCP/UDPのloopback、schemaの構築・差分・patch・plan、migrationのverify・backup・rollbackという限定経路がnative実行まで通ります。これは指定した入力と経路の証拠です。任意のURL、外部サービス、通信条件、schema、保存エンジンが同じように動くという保証ではありません。本巻では、これらを一括して「実装済み」と呼びません。

### 本巻の到達点

読み終えたとき、次の四点を自分の言葉で説明できることを目指します。

1. ネットワーク操作を、必要な能力、処理期限、`Result`、資源の生存期間とともに設計する。
2. 型付きの値、encoding、schema、転送されるバイト列を分け、往復変換と互換性を検査する。
3. 再試行できる失敗、結果が分からない状態、冪等性を区別し、再送前に必要な観測を選ぶ。
4. transactionのbegin、commit、rollbackを業務処理から分離し、途中失敗の後に残る状態を説明する。

以後の章では、API名を覚えることより、境界ごとの入力、判断、観測、非保証を追うことを優先します。正常例を読んだ後には、接続切断、部分的な入出力、重複、順序の入れ替わり、応答消失を当てはめ、どの状態なら安全に続行できるかを確かめます。

## 1. 外部境界とProtocol

この章では、同じ実行主体の中にある関数呼び出しと、通信相手とのやり取りを分けて考えます。送信側から見える返却値だけでなく、要求がどこまで進み、相手側にどの状態が残ったかを追います。

そのためのprotocol（通信契約）は、データの形だけを定めるものではありません。許される順序、成功と失敗、再送、重複、終了条件までを含みます。まず結果不明の状態を言葉にし、次に契約の構成要素、実行できる小例、応答消失の時間線へ進みます。

### 1.1 同じ実行主体の関数呼び出しとの違い

同じ実行主体の中にある関数呼び出しでは、呼び出し元と呼び出し先が一つの処理状態を共有します。関数が値を返せば、呼び出し元はその値を観測できます。例外や`Result`で失敗が返れば、少なくともその呼び出しが成功値を返さなかったことを確認できます。

ネットワーク要求では事情が違います。client（要求側）、transport（通信路）、server（応答側）は独立して進みます。要求側がバイト列を書き終えても、通信路が相手へ届けたとは限りません。応答側が要求を受け取っても、検査や保存を終えたとは限りません。保存をcommit（確定）しても、その応答が要求側へ届く前に接続が切れることがあります。

時系列で考えてみます。

1. 要求側が送信を開始する前に失敗する。
2. 一部または全部を書いた後、相手の受信状態が分からないまま切断する。
3. 相手が要求を受理した後、処理を確定する前に失敗する。
4. 相手が処理を確定した後、応答が失われる。
5. 応答を受け取った後、要求側が結果を記録する前に停止する。

要求側で観測した`timeout`は、このどこで時間を使い切ったかを単独では示しません。したがって結果を単純な成功と失敗の二値だけで記録すると、再送判断に必要な情報を失います。少なくとも`NotSent`（未送信）、`SentUnknown`（送信後の状態不明）、`Accepted`（受理済み）、`Committed`（確定済み）、`Rejected`（拒否済み）を区別できるようにします。

すべてのAPIがこの状態を直接返す必要はありません。ただし、後から確定できる手段は必要です。`operation ID`で処理を識別し、`idempotency key`で同じ操作の重複を検出し、状態照会のAPIで相手側の記録を確認します。「通信呼び出しが失敗した」ではなく、「どこまで分かり、どこから分からないか」を返すことが外部境界の設計です。

### 1.2 Protocolを構成する四つの面

protocol文書は、構造、順序、失敗、安全性の四つの面を一組で定めます。一つでも欠けると、通信する双方が同じ型定義を持っていても、同じ会話をしているとは限りません。

第一はメッセージの構造です。次を記録します。

- message kind（メッセージ種別）と各field（項目）の意味
- encoding（符号化方式）、大きさの上限、版
- sequence、correlation、idempotencyの各identifier（順序・対応・同一操作を識別する値）

第二は会話の順序です。接続開始、認証、要求、応答、終了のうち、何をどの順で送れるかを状態遷移として示します。認証前に業務要求を送れるのか、一つの接続で複数要求を並行できるのか、終了通知の後に追加データを許すのかを曖昧にしません。

第三は失敗時の規則です。時間切れ、再試行、重複、順序の入れ替わり、途中まで届いた通信単位をどう扱うかを定めます。結果を、成功、拒否、一時的な失敗、protocol違反に分類します。一時的な失敗であっても、同じ要求をそのまま再送して安全かどうかは別に判断します。

第四は安全性と運用証拠です。必要なcapability（能力）、authorization（権限確認）、audit（監査）、redaction（機密部分の伏字化）を定めます。対応する版と未対応の版にどう応答するかも含めます。未対応の入力を黙って別の意味に解釈しません。

型定義だけでは、メッセージを送れる順序や途中失敗を表せません。state machine（状態機械）だけでは、実際に流れるバイト列を復元できません。そのため、schema、状態遷移図、error table（失敗分類表）、example trace（通信例の時間線）を一組で保守します。変更時は四つを一緒に査読し、文書どうしの版ずれを防ぎます。

小さな変更でも四面を確認します。たとえば新しい任意項目を一つ加える場合、バイト列表現だけを直して終わりではありません。旧版の相手が未知項目を無視できるか、認証前後のどちらで送れるか、不正値をどの失敗に分類するか、監査ログに値そのものを残してよいかを確認します。必要な変更がない面にも「影響なし」という判断を残すと、未確認と無影響を区別できます。

### 1.3 実行例：転送用の外包みを先に検査する

<!-- book-example: V11-E001 -->
```reml
module Book.V11.WireEnvelope

type Envelope = new { version: int, kind: string, payload: string }

fn accepts(message: Envelope) -> bool {
  message.version == 1 && message.kind == "session"
}

fn main() -> int {
  let message = Envelope({ version : 1, kind : "session", payload : "42" })
  if accepts(message) then 0 else 1
}
```

このプログラムはネットワークにもJSONにも触れません。通信の前に決められる判断を、副作用のない小さな関数として切り出しています。入力は`Envelope`型の`message`です。外包みには、契約の版を表す`version`、メッセージ種別を表す`kind`、中身を表す`payload`があります。

`accepts`は二つの条件だけを調べます。`message.version == 1`で対応する版かを確認し、`message.kind == "session"`で既知の種別かを確認します。両方が真なら`true`、どちらかが偽なら`false`です。`main`は版1、種別`session`、中身`42`の値を作り、受理できれば終了値0を返します。この教材で観測するのは、外包みの受理判断と終了値です。

ここでは`payload`の文字列`42`が、業務上正しいsessionを表すかまでは調べていません。外包みを受理した後に、種別に対応するpayload schemaを選び、そのschemaで中身を検査します。未知の`kind`を既知のpayload型として先にdecodeすると、同じバイト列へ誤った意味を与えるおそれがあります。

失敗例も考えます。`version = 2`なら、種別が`session`でも現行の`accepts`は拒否します。`kind = "admin"`なら、版1でも拒否します。これは「新しい版や種別が永久に不正」という意味ではありません。現在の受信側が意味を共有していないため、安全のため解釈しないという判断です。

すでに公開した版1の意味を後から別の意味へ変えてはいけません。新しい意味には新しい版、別の種別、またはfeature negotiation（双方が利用可能な機能を合意する手順）を使います。なお、この例の成功は副作用のない外包み判断を公開MIRで実行できることを示します。JSONの符号化、socket送受信、schema検査、外部サービスとの通信まで実行できることは証明しません。

### 1.4 時間線で追う：応答だけが失われる場合

要求側Cが`CreateSession`を送る場面を考えます。Cは同一操作を識別する`idempotency key`としてKを選び、要求内容と一緒に送ります。応答側Sは要求を受理し、databaseへrecord（記録）をcommitします。同じtransactionの中で、K、要求内容のfingerprint（照合用の要約）、確定したresult（結果）も保存します。

ここまではS側で成功しました。しかしSがresponse（応答）を書いた直後に接続が切れ、Cは時間切れを観測します。Cには、未受信、処理中、確定済みのどれかを応答だけから判断する方法がありません。単純に新しい要求として再送し、Sが新しいrecordを作れば、同じsessionが重複します。

Cは新しいキーを作らず、同じKと同じ要求内容で再送します。SはKを検索します。保存済みのfingerprintが今回の要求と一致すれば、新しく処理せず、前回のresultを再生します。これにより、通信が少なくとも一回届く`at-least-once delivery`でも、業務上の効果を一回へ収束させられます。

同じKに異なる要求内容が付いてきた場合は、前回の結果を返してはいけません。Sは`key reuse conflict`（キー再利用の衝突）として拒否します。そうしないと、Cは異なる操作が成功したと誤認します。また、Kを保存する処理と業務recordの確定が別々なら、片方だけ成功する隙間が生まれます。両者を同じtransactionへ含めるか、途中状態から回復できる契約が必要です。

冪等性キーには運用上の境界もあります。protocol文書へ次を記録します。

- 保存期間: いつまで同じKを重複として認識するか
- scope: 利用者、接続先、操作種別のどこまでKが一意か
- fingerprint: どの要求項目を同一性の比較へ含めるか
- response replay: 元の応答をそのまま返すか、現在状態を再構成するか
- 照会方法: 保存期間内に結果を問い合わせるAPIと認証条件

この仕組みは通信をexactly-once（厳密に一回だけ配送）へ変えるものではありません。要求は複数回届き得ます。Sが同じ操作を見分け、確定済みの効果を重ねない契約によって、観測される業務結果を一回へ収束させます。次章以降でも、配送回数と業務効果の回数を分けて読みます。

## 2. Value、Encoding、Bytes、Frame

一つの値が通信相手へ届くまでには、意味を持つ値、表現規則、実際のバイト列、通信単位という四つの層があります。この章では各層の入力と出力を分け、どの検査がどこまで成功したかを追います。

JSONとして読めること、schemaへ適合すること、業務上有効であることは別の判断です。また、TCPの一回の読み書きは一件のメッセージ境界を保証しません。正方向・逆方向の往復性と、分割されたバイト列から安全に通信単位を復元する方法を順に確認します。

### 2.1 四層を分ける

第一層はdomain value（業務上の値）です。たとえば`Session { title, minutes }`は、題名と分数を持つ読書sessionという意味を表します。この段階ではJSONの括弧やネットワーク上の並びを考えません。「分数は正か」「題名は空でないか」のような業務規則を扱います。

第二層はencoding（符号化規則）です。値をJSONやCBORなどの表現へ写します。項目名、数字や文字列の表し方、escape規則はここで決まります。第三層のbytesは、符号化結果を実際に転送するoctet列です。同じ意味の値でも、空白や項目順、escape方法が違えば別のバイト列になり得ます。

第四層はframe（通信単位）です。TCPのような連続するbyte streamから、一件のmessage境界を復元します。代表的な方法には、先頭へ長さを置くlength prefix、区切りを置くdelimiter、長さや種別を持つ固定headerがあります。

ここで重要なのは、JSON textが一つできても、TCPの一回の`write`と相手の一回の`read`が対応するとは限らないことです。たとえば8バイトを書いても、相手は3バイトと5バイトに分けて読むかもしれません。二つの書き込みが、一回の読み出しへ結合される場合もあります。

受信側は、読めたbytesをframe decoderへ蓄積します。headerやpayloadがまだ途中なら、判断を急がず次の`read`を待ちます。UTF-8のcode point途中、長さprefix途中、payload途中のいずれでも同じです。完全なframeだけをmessage decoderへ渡し、そこから符号化解除、schema検査、業務検査へ進みます。

この順序なら、失敗位置を言い分けられます。frameが途中なら通信単位の復元失敗、JSONとして読めなければ符号化解除失敗、必須項目がなければschema不適合、`minutes = -1`なら業務規則違反です。一つの「不正なデータ」へ潰さず、次に取れる行動が変わる境界を残します。

### 2.2 Encodingとschemaは別の問いに答える

encoding（符号化規則）は、値をどの記号列へ写すかを定めます。たとえば`int`を数字tokenにする、文字列中の引用符をescapeする、配列の要素を区切る、といった表現上の規則です。JSONとして構文解析できるかは、この層の問いです。

schemaは、その表現の中にどの項目を要求するかを定めます。項目の型、値の範囲、未知項目の扱い、版もここで決めます。同じJSON encodingを使っていても、`title`だけを要求するschemaと、`title`と`minutes`を要求するschemaは同じ契約ではありません。逆に、同じschema上の値をJSONとbinary encodingへ写すこともできます。

受信後は判断を順番に進めます。

1. Decode: 入力をJSON objectとして読めるか。
2. Schema validation: 必須項目があり、各項目の型と範囲が契約に合うか。
3. Domain validation: `minutes > 0`など、業務上の不変条件を満たすか。
4. Authorization: 利用者がそのsessionを読み書きする権限を持つか。

たとえば`{"minutes": -1}`はJSONとして読めます。しかし題名が必須ならschemaで拒否され、負の分数はdomain validationで拒否されます。値が正しくても、別利用者のsessionならauthorizationで拒否されます。前段の成功を後段の成功へ読み替えません。

失敗記録も段階別にします。構文上の失敗には入力中のspan、schema不適合には項目へのpath、業務規則違反には安定した分類と対象項目、権限拒否には公開可能な理由を残します。すべてを`invalid JSON`へ潰すと、送信側が修正できる誤りと、権限管理者が直すべき問題を区別できません。

### 2.3 現行JSON APIで型表面を確認する

<!-- book-example: V11-B004 -->
```reml
module Book.V11.JsonSurface

use std.encode.json as Json

fn main() -> string {
  Json.stringify(Some(Json.string("session")))
}
```

現行registryにはJSONのnull、string、bool、number、array、objectを作るconstructorと、値を文字列へ変換する`stringify`が登録されています。この例の入力は文字列`"session"`です。`Json.string`がJSON文字列値を作り、`Some`で値ありを表し、`Json.stringify`が文字列表現を返します。

`std.encode.json`を`Json`という別名で参照できること、constructorの返却値を`stringify`へ渡せること、関数全体が`string`を返すことを公開の`check`と`test`で検査できます。さらに同じsourceを公開MIRで実行し、`"session"`相当のJSON文字列を生成して正常終了することを確認できます。

現行MIRはnull、string、bool、有限number、array、object、stringifyの選定sliceを扱います。object key順、文字列escape、`None`から`null`への対応は決定的なoracleで固定されています。ただしJSON textのparse、任意精度number、外部schema検証までをこの成功へ含めません。

この例はJSON parser、object項目のcanonical key order（正準なキー順）、number precision（数値精度）、encodeとdecodeの往復全体も証明しません。また`Some`と`None`をJSONの値とどう対応させるかはAPI契約に従う必要があり、この一例だけから一般化できません。実行証拠を読むときは、入力、到達した段階、観測値、非対象を一組で記録します。

### 2.4 コンパイル失敗例：Bool constructorへIntを渡す

<!-- book-example: V11-F003 -->
```reml
module Book.V11.JsonBoolType

use std.encode.json as Json

fn main() -> int {
  let _ = Json.bool(1)
  0
}
```

`Json.bool`は`bool`を受け取るconstructorです。このコードはその位置へ`int`の`1`を渡しています。入力型が一致しないため、主処理を実行する前の型検査で`type.mismatch`になります。失敗位置はJSON parserでもネットワークでもありません。

ここで型が守るのは「bool constructorへboolを渡す」というAPI契約です。`Json.bool(true)`へ直せば、この型誤りは解消します。しかし、型が通ったJSON値が業務上も正しいとは限りません。

たとえば`active`項目をJSON stringの`"true"`にした場合、JSON構文としては正しくても、schemaがboolを要求すればschema validationで拒否します。`active: true`がschemaに合っていても、その利用者に更新権限がなければauthorizationで拒否します。型検査、JSON構文、schema、業務規則、権限は別の停止点です。

負例を読むときは、単に「失敗した」で終わらせません。どの入力を与え、どの段階で、どの診断コードにより停止し、後段の操作が未実行であるかを確認します。この例では`Json.bool(1)`が入力、型検査が停止段階、`type.mismatch`が観測診断であり、JSON生成と外部操作は実行されません。

### 2.5 往復性は二つの向きで考える

値からバイト列を作り、もう一度値へ戻す正方向では、`decode(encode(value)) == value`を検査します。これは符号化した値の意味を、復号後にも保てるかという問いです。入力の例を一件だけ固定するのではなく、空文字、境界値、入れ子、未知項目などを含む性質として検査します。

ただし、ここで使う`==`の意味を先に決める必要があります。floatのNaNは通常の等値比較と相性が悪く、mapの項目順は意味を持たない場合があります。default項目を符号化時に省略したり、復号時に未知項目を保持・破棄したりする契約もあります。Unicode normalizationにより、見た目や意味が等しくてもcode point列が変わることがあります。

そのため、用途に合うsemantic equality（意味上の等値）かcanonical form（正準形）を定めます。たとえば項目順を無視し、欠落した任意項目を既定値として比較するなら、その規則自体をschema契約へ書きます。テストの都合だけで比較を緩めません。

逆方向の`encode(decode(bytes)) == bytes`は、通常は保証しません。入力JSONのwhitespace、objectのkey order、文字のescape表記が復号と再符号化で正規化されるためです。意味は同じでも、元のバイト列と一致しないことがあります。

一方、digital signature（電子署名）の検証や内容アドレスでは、バイト列そのもののidentityが必要です。その場合は「同じ実装なら同じ出力になった」というsnapshotだけでは不足します。項目順、空白、数値、escape、Unicodeを含むcanonical encodingをprotocolとして仕様化し、異なる実装どうしの固定fixtureで同じバイト列になることを検査します。

往復テストを読むときは、値の意味を保つ検査なのか、正準バイト列を保つ検査なのかを区別します。二つの等式は似ていますが、保証する対象と失敗時の修正先が違います。

### 2.6 Frame decoderは途中入力を状態として持つ

length-prefix方式では、先頭の固定長headerにpayloadの長さNを置きます。decoderはまずheader全体がそろうまで待ちます。4 bytesの長さ欄なら、2 bytesしか届いていない時点でNを推測してはいけません。

Nを読めたら、bufferを確保する前に上限を検査します。負値として解釈される表現、整数overflow、protocolで決めたhard maximumを超える長さを拒否します。先に大きなbufferを確保すると、短い悪意ある入力だけでメモリを使い切るおそれがあります。

payloadもN bytesがそろうまで「途中」という状態で保持します。たとえばNが5で、最初の`read`が2 bytesなら残り3 bytesを待ちます。次の`read`で二件分が届いた場合は、先頭5 bytesだけを一件目として取り出し、余りを二件目のheader解析へ残します。完全なframeだけをmessage decoderへ渡します。

delimiter方式では、payload中に区切り文字を含めるescape規則、区切りを探す最大長、最後まで区切りが現れない場合の扱いを定めます。上限なしに探索すると、入力が続く限りbufferが増えます。区切り文字が複数bytesなら、その途中で`read`が分かれる場合も扱います。

EOF（入力終端）の意味はbuffer状態で変わります。bufferが空ならnormal close（正常終了）です。headerやpayloadが途中なら`truncated` error（途中切れ）です。長さ0を許すprotocolではempty message（空のメッセージ）が一件あり得ますが、end-of-stream（入力終了）とは別です。

frame decoderのテストでは、一件を一度に渡す正常例だけでは足りません。headerの全分割位置、payloadの分割、複数frameの結合、上限ちょうどと上限超過、途中EOF、空メッセージを検査します。入力の分割方法が変わっても、復元されるmessage列と最終buffer状態が同じになることを確認します。

## 3. SchemaとVersion

通信する双方は、常に同じ時点で更新されるとは限りません。新しい送信側と古い受信側、古い保存データと新しい読み手が同時に存在します。この章では、schemaの変更を「新しいコードで読めた」だけで判定せず、組合せごとの互換性として確認します。

まず互換になり得る変更と破壊的変更を分け、次に現行Remlのschema・migration APIがどの証拠段階まで到達するかを確認します。最後に実際のconsumer（利用側）の期待を契約試験にし、snapshot更新を互換性判断の代わりにしない方法へ進みます。

### 3.1 Schema evolutionは更新順の組合せで考える

producer（生成側）とconsumer（利用側）は、同じ瞬間に更新されるとは限りません。配備中には、旧producerと新consumer、新producerと旧consumerが混在します。保存済みデータなら、何か月も前のwriterが作った値を現在のreaderが読む場合もあります。互換変更を名乗るには、必要な組合せを先に定めます。

任意項目の追加は互換になり得ますが、条件があります。旧consumerが未知項目を拒否せず無視または保持でき、新consumerが項目欠落時のdefaultを定義している必要があります。片方でも満たさなければ、「optionalだから安全」とは言えません。

required field（必須項目）の追加は、旧データに値がないため破壊的になりやすい変更です。項目型の変更も、旧readerと新writerの組合せを壊します。項目名と型が同じでも、意味の変更は非互換です。たとえば`minutes: int`を分から秒へ変更すると、型検査は通っても値を60倍誤解します。

意味を変える場合は、既存項目の解釈を静かに書き換えません。新しい項目へ単位を明示する、別のmessage kindを導入する、protocol版を上げるなど、双方が違いを検出できる形にします。semantic version（意味上の版番号）だけを付けても、各版の読み書き規則がなければ移行できません。

schema diffは項目の追加・削除・型変更といった構造差を見つける助けになります。しかし、`minutes`の単位や「空文字を未設定とみなす」といったbusiness meaning（業務上の意味）は自動差分だけでは分かりません。構造差の機械検査と意味の人手査読を組み合わせます。

変更判断には、旧→新、新→旧、保存済み旧データ→新readerという対象行を持たせます。各行について、読めるかだけでなく、同じ意味として読めるか、未知項目をどうするか、失敗時にどの版を報告するかを記録します。

### 3.2 現行schema・migration APIの証拠範囲

<!-- book-example: V11-B005 -->
```reml
module Book.V11.SchemaMigrationSurface

use std.encode.schema as Schema
use std.db.migration as Migration

fn build(name: string) -> Schema<Json> = Schema.schema(name, _builder => ())

fn main() -> int {
  let old = build("Session")
  let next = build("Session")
  let _: Result<MigrationPlan<Json>, MigrationError> =
    Migration.validate_migration(old, next)
  0
}
```

このコードは二つの公開面を組み合わせています。`std.encode.schema`はデータ構造のschemaを表し、`std.db.migration`は二つのschema間の移行計画を検査します。`build`は名前を受け取り、`Schema.schema`を使って`Schema<Json>`を返す小さな関数です。

`main`では`Session`という同名のschemaを`old`と`next`に作ります。続いて`Migration.validate_migration(old, next)`を呼び、その結果が`Result<MigrationPlan<Json>, MigrationError>`であることを型として確認します。終了値0は、このソースコード上での主処理の形を示します。

現行の公開経路では、このソースコードは`check`と`test`に加えて公開MIR実行も通ります。同名の空field schema二つから`MigrationPlan<Json>`を生成する最小planner sliceです。正準型は`MigrationPlan<T>`であり、型引数なしの別契約として扱いません。

この成功はfield builder全操作や任意`T`のruntime migration実行を意味しません。schema名が異なる場合は`migration.schema.name_mismatch`を持つ構造化失敗となり、nativeのverify・backup・rollbackは引き続きfeature付きの限定laneです。

別のnative固定パイプラインには、schemaのbuild、diff、patch、planと、migration planningの限定経路があります。そこでは用意した入力についてnative実行まで観測できます。ただし、各laneが証明するのは、特定のfield差分や狭いpayloadを扱う指定経路です。

固定パイプラインの成功を、任意のgeneric schemaへ広げません。生成したschemaの業務上のquality（品質）、すべての変更の互換性、production database engine（実運用データベース）での適用、障害時の永続性も一括保証しません。構造差を計画にできることと、その計画を本番データへ安全に適用できることは別の段階です。

この例には具体的な項目差分がないため、「同名schemaなら常に安全」という性質も示しません。実際の変更では、oldとnextの項目、型、default、意味、対象データを与え、差分、計画、適用前検査、backup、適用後verify、rollbackを別々に観測します。

### 3.3 Consumerの期待から互換性を検査する

schema provider（提供側）が「任意項目の追加なので互換」と判断しても、それだけでは十分ではありません。実際のconsumerが未知項目を拒否する実装なら、新producerの出力を旧consumerが読めずに壊れます。互換性は変更した側の意図ではなく、利用する組合せの観測で確かめます。

consumer expectation（利用側の期待）をcontract testにします。最低限、次の組合せをmatrixとして持ちます。

- old producer → new consumer: 旧出力を新しい読み手が同じ意味で読めるか
- new producer → old consumer: 新出力を古い読み手が安全に受理または明示的に拒否できるか
- storage old data → new reader: 保存済み旧データを新しい読み手が移行規則どおり解釈できるか

双方向通信なら、要求と応答にも別のmatrixが必要です。新しい要求を旧serverが拒否する場合、接続切断ではなく未対応版として応答できるかを確認します。読み取り成功だけでなく、既定値、未知項目、単位、列挙値、拒否診断までoracleへ含めます。

golden wire fixture（正解として固定する転送データ）には、protocol版と生成したソースコードのcommitを添えます。どの生成器が、どの版の契約から作ったかを追跡できなければ、差分が実装変更かfixtureの由来違いか判断できません。

fixtureが変わってテストに失敗したとき、すぐにsnapshotを更新して緑に戻してはいけません。まず変更が意図したものか、必要な旧新の組合せでcompatibleか、破壊的変更なら版と移行手順があるかを査読します。その判断を記録した後でfixtureを更新します。

snapshotは差分を見せる証拠であって、互換性の判断者ではありません。構造が同じでも意味が変わる場合があり、構造が変わっても双方の規則によって互換な場合があります。matrix、意味のoracle、fixtureの由来を一組で保守します。

## 4. URLは構造である

URLを単なる接続先の文字列として扱うと、解析、正規化、許可判断、実際の接続が一つに見えてしまいます。この章ではURLをscheme、host、port、path、queryなどの構成要素へ分け、文字列を読めたことと安全に接続できることを区別します。

まず副作用のない解析とネットワーク操作を分け、現行APIの証拠範囲と型負例を確認します。最後に正規化規則がcache key、署名、権限確認で食い違う危険を扱い、protocolが要求する一つの比較方法へそろえます。

### 4.1 URL解析とネットワーク接続を分ける

URL parse（解析）は、文字列をscheme、authority、host、port、path、query、fragmentへ分ける副作用のない操作です。たとえば`https://example.test:8443/v1?q=a`から、schemeの`https`、host、port、path、queryを取り出します。この時点ではDNSを引かず、接続も要求送信も行いません。

DNS resolve、socketのconnect、HTTP requestは外部状態へ触れる操作です。これらはネットワークのcapability（能力）を要求するeffectとして、解析とは別に扱います。URLを構文として解析できたことは、接続先が存在することも、安全であることも意味しません。

外部から受け取ったURLには段階的なpolicyを適用します。まず許可するschemeのallowlistを確認し、host名、明示port、credentialやuser-infoを検査します。DNS解決後は、得られたIP addressが許可範囲にあるかを確認し、実際にconnectするaddressと判断対象を結び付けます。

文字列prefixだけのSSRF対策は不十分です。`https://trusted.example@127.0.0.1/`のように、見た目の一部に許可名が含まれていても、実際のhostは別の場合があります。host名が許可されていても、DNSがprivate addressを返すことがあります。DNS rebindingでは、検査時と接続時で異なるaddressが返る危険があります。

redirectも新しい接続判断です。最初のURLが許可済みでも、応答の`Location`が別scheme、別host、禁止port、private addressを指すかもしれません。redirectごとに解析、policy、名前解決、接続先確認を繰り返し、回数上限も設けます。

安全な流れは、parse → 構成要素policy → resolve → address policy → connectです。各段階の入力と観測を記録し、解析失敗、policy拒否、名前解決失敗、接続失敗を別の分類にします。

### 4.2 現行URL APIの証拠範囲

<!-- book-example: V11-B001 -->
```reml
module Book.V11.UrlSurface

use std.net.url as Url

fn main() -> int {
  let parsed: Result<Url, UrlError> = Url.parse("https://example.test/v1")
  match parsed with
    | Ok(url) -> if Url.to_text(url) == "https://example.test/v1" then 0 else 1
    | Err(_) -> 1
}
```

このコードの入力は`https://example.test/v1`という文字列です。`Url.parse`は解析結果を`Result<Url, UrlError>`として返します。`Ok(url)`なら`Url.to_text`で文字列表現へ戻して期待値と比較し、一致すれば終了値0を返します。解析失敗なら`Err`の枝で終了値1を返します。

現行の公開`check`と`test`では、モジュール参照、`string`入力、`Result`返却、match、`to_text`の型表面を検査できます。同じ教材は公開MIRでも終了値0まで完遂し、HTTPSの既定portを省略した正準文字列へ往復します。

runtime責任層にはparse/buildのroundtrip testがあり、native固定パイプラインにも限定されたURL往復経路があります。これらは公開MIRとは別の証拠です。指定入力と責任層での成功を、任意のURL、全実行エンジン、外部接続へ広げません。

URLの往復では、元文字列との完全一致が常に正しいoracleとは限りません。仕様上、schemeを小文字にする、空pathを`/`にする、既定portを省略するなどのnormalizationがあります。たとえば入力が`HTTPS://example.test:443`なら、正準表現が小文字scheme、`/`付き、既定portなしになる契約も考えられます。

したがって用途に応じて、parsed component（解析済み構成要素）かcanonical text（正準文字列）を比較します。host、port、pathなど意味のある構成要素を確認する試験と、正準化済み文字列を確認する試験を分けます。元の綴りを保存する必要がある場合も、接続判断に使う正準構造とは別の値として保持します。

### 4.3 コンパイル失敗例：URL解析へ `int` を渡す

<!-- book-example: V11-F001 -->
```reml
module Book.V11.UrlInputType

use std.net.url as Url

fn main() -> int {
  let _ = Url.parse(42)
  0
}
```

`Url.parse`はURL候補の`string`を要求します。このコードは`int`の`42`を渡すため、URL解析を実行する前の型検査で`type.mismatch`になります。入力がURLとして正しいかを調べる段階には到達しません。

`Url.parse("42")`へ変えれば型は合いますが、構文上のURLとして受理できるとは限りません。scheme、host、port、percent encodingなどが不正な文字列は、`Result`の`Err(UrlError)`として扱います。型検査成功と解析成功を分けます。

解析成功後にもDNS解決、policy検査、接続があります。parse errorをDNS failureやnetwork failureへ分類すると、利用者は文字列を直すべきか、名前解決を再試行すべきか判断できません。型不一致、URL構文不正、policy拒否、DNS失敗、接続失敗を別の停止点として残します。

この負例で観測するのは、入力`42`、型検査段階、診断コード`type.mismatch`、後段未実行です。URL parserやネットワークの挙動を試す例ではありません。

### 4.4 URL normalizationの罠

同じresourceを指すURLでも、文字列は一つとは限りません。既定portの明示と省略、percent encoding、`.`や`..`のdot segment、hostの大文字小文字、IDN表記によって、見た目の文字列が変わります。反対に、見た目が似ていても異なるhostやpathを指す場合があります。

危険なのは、cache key、signature、authorizationが別々のcanonicalization（正準化規則）を使うことです。権限確認が許可した文字列と、実際の接続やcacheが解釈する構造が違えば、検査を迂回するbypassが生まれます。

protocolではcanonical request targetを一つ定めます。scheme・host・port・path・queryをどの順序で正規化し、percent encodingをどこまでdecodeし、dot segmentをいつ除くかを固定します。署名する側と検証する側は、同じ規則から得た同じbytesを使います。片方だけが再正規化してはいけません。

処理順も契約です。percent decodeの後に`..`が現れる入力を、decode前だけ検査するとpath境界を越えることがあります。host名を文字列で許可した後、別のIDN表記へ変換して接続する場合も、許可判断と接続対象がずれないようにします。

query parameterの順序には特に注意します。一般には順序に意味がないものとしてsortできそうに見えますが、同じkeyの複数値や署名対象、server固有のAPIでは順序が意味を持つ場合があります。application protocolが順序に意味がないと明記したときだけ並べ替えます。

試験では、元文字列の一致だけを見ません。許可判断、canonical target、署名bytes、cache key、実際の接続先が同じ構造を指すことを一組で確認します。一般URL標準が許す表記揺れと、個別protocolが定める意味を分けることが正規化の目的です。

## 5. TCP StreamとPartial I/O

TCPは順序付きのbyte streamを提供しますが、一回の読み書きと一件のメッセージは対応しません。この章では接続成功、会話の開始、部分入出力、方向ごとの終了を別の状態として追います。

現行socket APIの型表面と限定されたruntime証拠を分けたうえで、戻り値Nから残りを処理する反復、時間切れ・取消し・readiness、half-closeとEOFを確認します。返却値だけでなく、streamとlistenerの最終状態を観測します。

### 5.1 Connectは会話成功ではない

TCPの`connect`成功が示すのは、transport（通信路）の接続を確立できたことです。application handshake、authentication、request acceptanceはまだ終わっていません。相手が期待するprotocolを話すことも、要求を受理する権限があることも証明しません。

時間制限も一つにまとめません。connect timeoutは接続確立、handshake timeoutはprotocolや暗号の初期対話、request deadlineは要求と応答の全体に対する期限です。どの段階で時間を使ったかにより、診断と再試行判断が変わります。

全体deadlineが10秒なら、各段階へ独立した10秒を与えてはいけません。接続に3秒使った後は、単調時計からremaining budget（残り時間）を再計算し、handshakeと要求へ配分します。各段階が上限いっぱい待つと、利用者が指定した全体期限を超えます。

成功も段階別に観測します。socket接続、handshake完了、認証成功、要求受理、業務処理確定、応答受信を別のeventとして記録します。途中で失敗した場合は、接続済みstreamを誰がcloseするか、相手側に要求が届いた可能性があるかも確認します。

### 5.2 現行socket APIの証拠範囲

<!-- book-example: V11-B003 -->
```reml
module Book.V11.SocketSurface

use std.net.socket.tcp as Tcp
use std.net.socket.udp as Udp

fn main() -> int {
  let _: Url -> Result<TcpStream, NetError> = Tcp.connect
  let _: Url -> Result<TcpListener, NetError> = Tcp.listen
  let _: Url -> Result<UdpSocket, NetError> = Udp.bind
  0
}
```

このコードはTCPとUDPの公開型表面を一か所で確認します。`Tcp.connect`は`Url`から`Result<TcpStream, NetError>`、`Tcp.listen`は`Result<TcpListener, NetError>`、`Udp.bind`は`Result<UdpSocket, NetError>`を返す関数として束縛します。ここでは関数を呼ばず、期待するsignatureと一致することを型検査します。

現行の公開`check`と`test`は通ります。この関数値fixture自体は通信を行いませんが、別のdirect fixtureで`Tcp.connect`と`Udp.bind`へ到達すると、公開MIRは対象operation IDを保持した`execution.mir.operation_unsupported`で停止します。socket作成や通信の成功を主張せず、engine境界を明示します。

別の固定パイプラインには、TCPのconnect、listen、accept、close、lifecycleと、UDPのsend、receive、close、lifecycleをloopbackで確認するruntime責任層があります。さらにTCPは`read(stream, max_bytes)`、`write(stream, bytes)`、`shutdown(stream, ShutdownMode)`を公開し、partial read、write count、EOF、half-close、close後失効を動的loopback portで固定します。

loopback成功はinternet reachabilityを証明しません。DNS、router、firewall、proxy、TLS、外部serverは経路に含まれません。また、一つのnative対象で通ったことをAOT、JIT、Wasmなど公開engine間のparityへ一般化しません。

証拠を記録するときは、型表面、公開MIR、固定パイプライン、runtime責任層を別行にします。各行に入力、capability、target、観測結果、非対象を残すと、「実装済み」という一語がどの範囲を指すかを明確にできます。

### 5.3 Partial read/writeは戻り値Nから続ける

`write`へ1,000 bytesを渡しても、一回で全部を送れるとは限りません。戻り値Nが400なら、先頭400 bytesだけが進み、残り600 bytesを次回へ渡します。元の先頭から再送すると重複するため、offsetをNだけ進めます。

反復ごとに、残量、deadline、取消し状態を確認します。N=0は「成功して全量完了」ではありません。進捗なし、接続終了、API固有の状態のどれとして扱うかをruntime契約で確認し、無限反復を防ぎます。

`read`も要求量未満で正常に返ります。1,000 bytesのbufferへ100 bytesだけ届くことは失敗ではありません。必要なframe長が分かっているなら蓄積し、完全になるまで続けます。一件のmessage sizeと一回の`read`量を結び付けません。

would-block時に同じ操作を直ちに繰り返すとbusy spinになります。schedulerへyieldし、readiness通知を待ちます。待機から戻るたびに単調時計からremaining budgetを再計算し、元のtimeoutを毎回与え直しません。

取消し後は待機を終了させるだけでなく、streamをcloseし、blocked operationがwakeされるかを確認します。最終oracleには返却結果、送受信済みbytes、未送信残量、stream状態、孤立した待機操作の有無を含めます。

### 5.4 Half-closeとEOF

TCPは送信方向と受信方向を別々に閉じられます。peerがwrite sideを閉じ、こちらがEOFを観測しても、こちらのwrite sideが開いていればresponseを書ける場合があります。これがhalf-closeです。「相手からはもう来ない」と「こちらからも送れない」を同じ状態にしません。

EOFは「今はdataがない」という一時状態ではありません。そのdirectionでは今後bytesが届かないことを示す終端です。would-blockやreadiness待ちと区別します。EOFを待機可能な空読みとして扱うと、来ない入力を永久に待つことになります。

EOFの意味はframe decoderの状態で変わります。bufferが空、または完全なframe境界の直後ならnormal endになり得ます。長さheaderやpayloadの途中なら`truncated message`であり、protocol violationとして扱います。空messageを許す場合も、長さ0のframeとEOFは別のeventです。

closeも成功の一通りだけではありません。正常close、二重close、無効handleのclose、close自体の失敗を分けて試験します。listenerを閉じても、すでに`accept`されたstreamのlifetimeが直ちに終わるとは限りません。listenerと各streamの所有者、close責任、最終状態を個別に確認します。

固定runtimeにはinvalid/double closeのfailure oracleがあります。ただし、これはruntime責任層の限定証拠であり、書籍の公開fixtureが同じ経路を実行した証拠ではありません。本文では証拠levelを分け、公開API、固定runtime、実際の運用経路を一括りにしません。

試験のoracleには、各方向の開閉状態、decoder buffer、返却結果、未送信bytes、handleの有効性を含めます。返却値だけでなく、終了後に何が再利用でき、何が永久に閉じたかを観測します。

## 6. UDP Datagram

UDPは一件ごとのdatagram境界を保ちますが、到着、順序、重複排除、相手の処理完了を保証しません。この章では「境界がある」と「確実に届く」を分け、必要な保証をapplication protocolで補う方法を考えます。

最大payload、sequence、message ID、重複方針、確認応答、保持期間、下流容量を順に確認します。損失を許せるデータと許せないデータで設計を分け、UDPの無制限再送をTCP相当とみなしません。

### 6.1 Message境界と配送の非保証を分ける

UDPは一回の送信を一つのdatagramとして扱い、受信側でもdatagram境界を保ちます。しかしdelivery（到着）、到着順、重複排除は保証しません。一件目が失われ、二件目が先に届き、同じ一件が二度届く可能性をapplication側で考えます。

大きなdatagramは経路上でfragmentationされる可能性が高まり、一片の損失で全体を復元できなくなります。application protocolは最大payloadを決め、必要ならsequence、message ID、duplicate policyを持ちます。IPの理論上限ではなく、対象経路と損失時の再送費用から上限を決めます。

`send_to`の成功が示すのは、local stackが送信要求を受理したことです。peerの受信、decode、業務処理、保存完了までは証明しません。返却値を遠隔処理の成功へ読み替えない点はTCPと同じです。

相手の受理を確認するなら、application protocolへackを加えます。ただしack自体も失われます。送信側は結果不明になり、同じmessageを再送する場合があります。受信側にはidempotencyまたは重複排除が必要です。

観測には送信試行数、local受理、peer受信、重複数、順序ずれ、drop、ack時間切れを分けて残します。「UDP送信成功」という一項目だけでは、どの保証まで得たか判断できません。

### 6.2 時間線で追う：重複datagram

clientがsequence 7のmetrics batchを送り、ackを受け取る前に時間切れになったとします。結果が分からないため、同じdatagramを再送します。serverが初回分と再送分の両方を受け取ると、単純加算では同じmetricsを二重計上します。

serverはsender identityとsequenceを組にして、最近処理した範囲をdedup windowへ保持します。sequence 7とpayload fingerprintが保存済み内容に一致すれば、業務処理を繰り返さず、前回と同じackを返します。同じsequenceに異なるpayloadが来た場合は、再送ではなくprotocol violationとして拒否します。

windowを永久には保持できません。保持件数と有効期間を決め、session epochをsequenceと組み合わせます。古すぎて重複判定できないsequenceは推測で受理せずrejectし、clientへ新sessionの開始を求めます。

ここで増えるのはapplication stateです。senderごとのwindow、fingerprint、ack結果、期限切れ処理がメモリと保存領域を使います。ネットワークが提供しない重複排除を補うと、必ず容量、保存期間、cleanupを含むresource contractが生まれます。

試験では初回、同一再送、異内容再利用、window境界、epoch変更を別々に与えます。観測するのは処理回数、保存値、返したack、window量です。

### 6.3 Backpressure

UDPの`send`を速く繰り返しても、downstream capacityは分かりません。送信側のlocal socket bufferが満杯になったり、途中経路やreceiverがdatagramをdropしたりします。送信呼び出しの成功数だけをthroughputとみなしません。

観測には送信試行、local拒否、buffer量、receiver受信、drop推定、処理待ち時間を含めます。送信速度と受信・処理速度の差が続くなら、どこかで損失または資源増加が起きます。

損失を許せるmetricsならsamplingやcoalescingで量を減らします。損失を許せないデータなら、TCP、ack付きprotocol、durable queueなど、必要な順序・再送・保存契約を持つ方式を選びます。

「UDPをretryすればTCPと同じ」にはなりません。順序制御、重複排除、flow control、再送期限、接続状態をapplication側で実装する責任が増えます。必要な保証と運用費用を比較してtransportを選びます。

## 7. HTTP RequestとResponse

HTTPでは、接続に成功しただけでは処理の成功を判断できません。requestを組み立て、responseを読み、statusとbodyをapplicationの結果として解釈するまでに、異なる失敗境界があります。

この章では、method、header、body、redirectを順に追います。どの層で失敗したかを分けると、再試行してよい条件と、記録すべき証拠を具体的に決められます。

### 7.1 HTTPはmethodとstatusのprotocol

HTTP clientは、URLへbytesを送るだけの道具ではありません。requestにはmethod、header、bodyがあり、responseにはstatus、header、bodyがあります。さらにredirect、cache、content encodingも結果の解釈に関わります。同じURLでも、methodやheaderが違えば別の操作です。

methodには、再試行判断の手掛かりになる性質があります。GETは通常safeかつidempotentとされます。safeは資源を変更する目的のmethodではないこと、idempotentは同じrequestを複数回送っても意図した効果が一回の場合と同じことを表します。ただし、これらはmethodの意味上の契約です。実際のserverがGETで課金や削除をしないことはapplication reviewで確認します。

POSTは一般にnon-idempotentです。応答を受ける前に接続が切れた場合、serverが処理前だったのか、作成後だったのかをtransport errorだけでは判定できません。無条件に再送すると二重作成になり得ます。作成操作へidempotency keyを付け、serverが同じkeyの結果を再利用するprotocolなら、この曖昧さをapplication層で狭められます。

status codeも、domain outcomeそのものではありません。次の境界を分けます。

1. DNS、接続、TLS、readなどのtransport error
2. HTTPとして読めたresponseのstatus
3. bodyのcontent type、サイズ、schemaを確かめるdecode
4. decode済みの値を業務規則へ照らすdomain rejection

たとえば、2xxでも必須fieldがなければdecode失敗です。429などの4xxでも、待機条件が明確なら再試行対象になり得ます。5xxでもrequestがすでにcommitされた可能性は残ります。「statusが成功なら全処理成功」「5xxなら未実行」と短絡せず、各層の証拠を保持します。

再試行方針は、method名だけでなく、操作の副作用、idempotency key、request bodyの再送可能性、serverが返した待機情報を組み合わせて決めます。HTTPのsyntaxを読めたことと、applicationが望む状態へ到達したことを分離するのが、この章の出発点です。

### 7.2 Current HTTP surface

<!-- book-example: V11-B002 -->
```reml
module Book.V11.HttpSurface

use std.net.http as Http

fn main() -> int {
  let _: ClientConfig -> Client = Http.client
  let _: (Client, Request) -> Result<Response, HttpError> = Http.request
  0
}
```

この例は、`std.net.http`が公開する二つの入口を型として確かめます。`Http.client`は`ClientConfig`から再利用可能な`Client`を作り、`Http.request`はそのclientと`Request`を受け取って`Result<Response, HttpError>`を返します。HTTP失敗を例外的な脱出ではなく、呼び出し側が分岐する値として表す形です。

ただし、このsourceがcheck/testを通ることと、public MIR経路でHTTP通信を完走できることは、同じことの証拠ではありません。`ClientConfig`と`Request`を実際に構築するdirect fixtureはfrontendを通過し、現在のpublic MIR runでは`std.net.http.client`または`std.net.http.request`を保持した`execution.mir.operation_unsupported`で停止します。この例から確認できるのは公開名と関数型までであり、record値の構築を型検査できても、実送信やresponse fieldの利用までを実行で証明したことにはなりません。

一方、native fixed ownerでは、次の境界を個別に検証しています。

- GETとPOSTの正常経路
- request headerの送信とresponse headerの受信
- 不正なstatus lineやheaderをprotocol errorにする経路

ここでいうfixed ownerは、選択したfixtureとruntime bridgeを固定して確かめる試験所有者です。この検証は、public API全体の実行可能性や、一般的なHTTP parserの完全性を代替するものではありません。

current practical/fixed pipelineの中心はGETとPOSTです。multi-value header、header名のcase folding、より豊かな正規化はdeferredです。そのため、将来対応予定の表面を現在利用可能な契約として書きません。とくに、「一値のMapで複数値headerを安全に表せる」「任意の大小文字が自動的に同一視される」と推測しないでください。

この型の読み方は「何が返るか」だけで終わりません。`HttpError`がtransport、HTTP decode、policyのどこまでを区別するか、`Response`のbodyをどの上限で読むか、clientの設定がredirectごとにどう再評価されるかを後続節で確かめます。型表面、実行経路、試験範囲を分けると、current truthを保ったままAPIを説明できます。

### 7.3 Compile-fail: ClientConfig

<!-- book-example: V11-F002 -->
```reml
module Book.V11.HttpConfigType

use std.net.http as Http

fn main() -> int {
  let _ = Http.client("fast")
  0
}
```

`Http.client`が受け取るのは`ClientConfig`です。この例は、速度を表したつもりの`string`を直接渡しているため、`type.mismatch`になります。compilerは通信を始める前に、呼び出しの形が公開型契約と一致しないことを検出します。

このcompile-failが防ぐのは「設定recordではない値を渡す」という種類の誤りです。どのfieldを持つ`ClientConfig`が妥当かまでは、文字列との型不一致だけでは証明できません。正しいrecord型を構築できても、値同士の関係や運用policyは別に検証します。

たとえば、次の値は型が合っていても拒否対象になり得ます。

- 負のtimeoutや実装上限を超えるtimeout
- 許容範囲を超えるredirect回数
- clientが管理するreserved headerの上書き
- 不正な文字を含むheader名や値

この区別は、compile-time validationとruntime/config validationの責任を明確にします。型検査は`string`を`ClientConfig`として扱う誤りを止めます。値検査は、正しい型の内部にある危険な設定を止めます。型が通ったことを「安全なHTTP設定が完成した」という意味へ広げません。

default headerとrequest固有headerを併用するなら、merge ruleもclient contractの一部です。同名keyでrequest側を優先するのか、重複を保つのか、禁止するのかを決めます。HTTPのheader名はcase-insensitiveなので、`Authorization`と`authorization`を別keyとして単純に保持すると、reserved header検査をすり抜ける可能性があります。

設定失敗では、secretを含むheader値を診断へ出しません。field名、違反した制約、許容範囲、診断keyを記録すれば、値そのものを漏らさず修正できます。この例は型境界を固定し、値の検証とheader正規化は後続の契約として残します。

### 7.4 Header contract

HTTP header名はcase-insensitiveです。`Content-Type`、`content-type`、`CONTENT-TYPE`は同じfield名として扱う必要があります。そのため、通常の`Map<string, string>`が行う大小文字を区別したkey比較を、そのままheader contractに使えるとは限りません。

表現方法には、受け入れ時に名前をcanonical lowercaseへ正規化する方法と、case-insensitive lookupを持つ専用`HeaderMap`を使う方法があります。どちらを選んでも、挿入、検索、重複検査、reserved header検査で同じ規則を使います。ある経路だけ大小文字を区別すると、設定時に拒否したはずのheaderを別表記で追加できてしまいます。

値の個数も契約です。単一値だけを許すfieldと、複数行を保持するfieldを分けます。複数値をcommaで結合できるfieldがある一方、`Set-Cookie`のように一値Mapへ潰したり、無条件にcomma結合したりしてはいけないfieldがあります。APIが一値しか表せない段階では、最後の値を黙って採用せず、重複を拒否するなど制約を明示します。

headerはbody framingにも関わります。少なくとも次の不整合は、曖昧な解釈で先へ進めずprotocol errorにします。

- `Content-Length`と実際に受信したbody長が一致しない
- 複数の`Content-Length`が異なる値を示す
- `Content-Length`と`Transfer-Encoding`の組合せが実装契約に反する
- header lineの終端やfield構文が不正である
- 行ごとまたは全体のsize上限を超える

request smugglingを防ぐには、frontend proxyとbackendが同じbytesを同じrequest境界として解釈する必要があります。片方が`Content-Length`を優先し、もう片方が`Transfer-Encoding`を優先すると、後続bytesの所属がずれます。client側でも曖昧なresponse framingを許すと、接続再利用時に次のresponseとの境界を失います。

current fixed failure oracleは、選択したmalformed headerやduplicate headerを成功・失敗へ正しく分類することを確かめます。ただし、その合格を一般的なHTTP parserの完全性へ広げません。未検証の構文、複数値の意味、大小文字正規化は、それぞれ明示的な契約と試験が必要です。

### 7.5 Body limitとstreaming

response全体を`bytes`へ集めるAPIは扱いやすい一方、受信量に比例してmemoryを使います。body sizeの上限を設け、上限を超えた場合は正常な巨大値として返さず、明示的なerrorにします。上限はread前に宣言値を検査するだけでなく、read中にも実際の受信bytesを数えて強制します。

`Content-Length`は早期拒否の手掛かりになりますが、唯一の根拠にはしません。値が欠けている、誤っている、またはchunkedなど別のframingを使うresponseでも、実受信量は増えます。宣言値が上限内でも、実bodyが上限を超えた時点で読み込みを止めます。反対に、宣言値より短く終了したresponseは、成功した小さなbodyではなくframing違反として扱います。

圧縮bodyには二つの量があります。network上のcompressed bytesが小さくても、展開後のbytesが極端に大きくなることがあります。そのため、compressed sizeとexpanded sizeの両方へ独立した上限を置きます。比率だけに頼らず絶対量も制限し、展開処理のCPU時間や一時bufferも観測します。

大きなbodyを正当に扱う用途では、全体を集めずstreamとして下流へ渡します。ただし、streamingに変えるだけでは無制限受信を解決できません。parserや保存先が処理できる量に合わせ、downstream demandをnetwork readへ返します。待ち行列が増え続ける設計は、memory上限を別の場所へ移しただけです。

streaming parseが途中で失敗した場合は、error値に加えてconnectionの状態を判断します。選択肢は、残bodyを安全な上限内でdrainして接続を再利用する、接続をcloseする、protocolが提供するresetを送る、のいずれかです。どの方法を選ぶかは、残量、framingの信頼性、接続共有、deadlineに依存します。

未読bytesを残したまま接続をpoolへ戻すと、そのbytesを次のresponse先頭として読んでしまう可能性があります。これはdesynchronizationであり、次のrequestへ別responseを対応付ける重大な境界違反です。body decodeの失敗を返すときも、同時に「接続を再利用できるか」を確定させます。

観測には、宣言長、compressed/expanded受信量、上限を超えた段階、drain量、接続を再利用したかを残します。body内容やcredentialは記録しません。資源上限とprotocol状態を同じ失敗処理で閉じることが、安全なbody APIの契約です。

### 7.6 Redirect

redirectは、最初のrequestの続きに見えても、新しい宛先へのrequestです。最初のURLがpolicyを通ったことを理由に、移動先を自動承認してはいけません。redirectを一段たどるたびに、URL policy、network capability、credential forwardingを再評価します。

少なくとも、次の遷移を検査します。

- HTTPSからHTTPへ安全性を下げるdowngrade
- 元と異なるhostやportへの移動
- public addressからprivate addressやloopbackへの移動
- 許可していないschemeへの移動

別hostへ移るときは、`Authorization`、Cookie、署名付きheaderなどを既定で転送しません。host名が似ている、同じ組織が運用している、という推測だけではcredential forwardingの根拠になりません。転送を許すなら、対象originとcredential種別を明示したpolicyが必要です。

回数上限は無限redirectを止めますが、loopの説明には十分ではありません。訪問済みのcanonical URLを記録し、同じ宛先へ戻った時点でloopとして止めます。canonicalizationではscheme、host、既定port、path、queryの扱いを固定します。正規化規則が経路ごとに違うと、表記を少し変えたloopを見逃します。

statusごとのmethod rewrite ruleもclient contractとして明示します。301、302、303、307、308を受けたとき、POSTをGETへ変えるのか、元のmethodとbodyを保持するのかを、実装の慣習へ暗黙に委ねません。呼び出し側が副作用を想定したPOSTを、知らない間に別methodへ変えると、domain上の意味が変わります。

methodとbodyを保持して再送する場合、bodyが再読可能であることを確かめます。すでに消費したstreamを同じ内容として再生できるとは限りません。また、同じ操作を再送してよいかというidempotency判断も必要です。再読可能性はbytesを再構築できるか、idempotencyは副作用を重複させないか、という別の問いです。

redirect失敗の診断には、段数、拒否した遷移の分類、元と移動先のredacted origin、適用したpolicyを残します。credential値や完全なqueryは残しません。redirectは単なるURL置換ではなく、authorityと操作意味を再審査する境界です。

### 7.7 Walkthrough 3: malformed response

このwalkthroughでは、loopback serverが意図的に壊れたHTTP responseを返します。status lineは送りますが、続くheader lineからfield名と値を区切るcolonを取り除きます。TCP接続とbytesのread自体は成功するため、transport層だけを見れば正常です。

clientは、受け取ったbytesをHTTP responseとしてdecodeする段階で停止します。header構文が契約を満たさないため、結果は`ProtocolViolation`です。status lineの数字だけを先に採用したり、不正なheaderを無視してbodyへ進んだりしません。body parserやdomain decoderは、HTTP messageの境界が確定した後にだけ呼び出します。

処理の順序を並べると、停止位置が明確になります。

1. loopback addressへ接続する
2. request bytesを送る
3. response bytesを読む
4. status lineを読む
5. header lineの構文検査で失敗する
6. `ProtocolViolation`を返し、body/domain decodeは実行しない

この分類により、「network errorだった」「domainがrequestを拒否した」という誤った診断を避けられます。transportはbytesを運びましたが、HTTP messageとして信頼できる構造にはなっていません。接続の再利用についても、message境界を確定できないため安全とはみなさず、closeする判断が必要です。

auditには、request URLをredactした識別情報、statusが未確定であること、受信bytes数、失敗までのelapsed、diagnostic keyを残します。headerやbodyの生bytesはcredentialや個人情報を含み得るため、そのまま記録しません。調査に必要なら、安全な上限とredactionを適用した断片またはhashを別policyで扱います。

runtime owner `net_bridge_http_response_malformed_header_matches_failure_oracle`は、この入力と期待する失敗分類をselected runtime bridge上で再現し、passします。証明できるのは、固定したmalformed responseがそのownerで期待どおり失敗することです。

このpassは、public `Http.request` fixtureがMIR経路で動作する証明ではありません。また、あらゆる不正headerを網羅したHTTP parser適合性試験でもありません。public型表面、runtime bridgeのfailure oracle、一般的parser契約を分けて記録することで、合格した範囲を過大評価せずに回帰を防げます。

## 8. Capability、Deadline、Cancellation

network処理は、接続方法だけでは安全に完結しません。「その宛先へ何をしてよいか」「いつまで待つか」「中止後に何を残さないか」を同じ操作契約に含めます。

この章では、capabilityをauthorityとして検査し、入口deadlineを各段階へ伝え、結果不明を再試行判断へ渡します。最後に、cancellation後のtask・connection・pool slotを確実に片付けるまでを追います。

### 8.1 Network capability

`effect {net}`は、関数がnetwork効果を持つことを型・効果の表面で示します。ただし、「networkを使う可能性がある」という分類だけでは、実行時に許可する操作の範囲を十分に表せません。authorityの検査には、より具体的なcapabilityを使います。

たとえば、`net.http.client`、`net.tcp.connect`、`net.tcp.listen`、`net.udp.bind`は異なる操作です。外向きHTTP clientを許されたcomponentが、任意のraw TCP socketを開いたり、server portでlistenしたりできるとは限りません。client outboundとserver listenは、通信方向も公開範囲も異なるauthorityです。

検査を「capability handleを取得できたか」だけで終えません。実際の操作ごとに、次の要素を照合します。

- operation categoryが許可対象か
- destinationのscheme、host、portがpolicy内か
- DNSで得たaddressが許可network範囲内か
- redirect後の新しいoriginにも同じ許可があるか

host名が許可listにあっても、DNS結果がloopbackやprivate addressへ変わる場合があります。名前だけを検査して接続先addressを検査しないと、authority境界を迂回されます。反対にaddressだけを見ても、credential forwardingやTLS名の契約は判断できません。名前、解決結果、最終接続先を段階ごとに検査します。

redirectも新しい操作です。最初のURLが許可されていても、移動先が別host、別port、別schemeならcapabilityとdestination policyを再評価します。HTTP client capabilityを「redirect先ならどこでも接続可能」というambient authorityへ変えません。

capability handleをtaskへ渡すと、権限を使えるlifetimeもtaskへ渡ります。親scopeがcancelされた後にdetached network taskが残ると、呼び出し側が終了したと思った後も通信を続けてしまいます。structured concurrencyのscope内でtaskを所有し、cancel後はterminal joinとhandle cleanupまで待ちます。

auditにはcapability ID、operation category、redact済みdestination、許可または拒否したpolicy ruleを残します。capabilityのsecret token、credential、完全なqueryは記録しません。IDは権限の出所と利用を追跡するための参照であり、権限そのものを再利用できる値であってはいけません。

effectは「network効果がある」、capabilityは「このnetwork操作を許す」、destination policyは「この宛先を許す」を担当します。三つを分けると、広い効果分類を過大な実行権限へ読み替えずに済みます。

### 8.2 Deadline propagation

一回のHTTP操作には、DNS、connect、TLS、request write、response headers、body readなど複数の段階があります。呼び出し側が示した入口deadlineは、操作全体の終了時刻です。各段階へ独立した固定timeoutを与えて順番に消費すると、合計時間が入口のSLOを超えてしまいます。

各段階を始める前に、現在時刻からdeadlineまでのremaining budgetを計算します。段階固有の上限がある場合は、`min(remaining budget, stage limit)`をその段階へ渡します。remaining budgetが開始に必要な最小時間を下回るなら、成功見込みのないI/Oを開始せず`DeadlineExceeded`を返します。

たとえば、全体deadlineまで100msしかない時点で、最大500msのDNS timeoutを新しく開始しません。DNSへ渡せるのは残り100ms以下です。DNSが80msを使えば、connect以降に残るのは20ms未満になります。各段階が「自分のtimeout内だった」と主張しても、全体deadlineを超えれば操作契約違反です。

時間の起点にはmonotonic clockを使います。wall clockは時刻補正で前後するため、経過時間とremaining budgetの計算には向きません。外部へ記録する時刻と、deadline判定に使う単調時刻を分けます。

deadlineに到達しただけでは、blocked I/Oが自動的に戻るとは限りません。socket close、runtime cancellation、platform固有の中断機構などで待機をwakeし、taskを終了へ進めます。timeoutを返した後もbackground readが残る設計では、資源と権限のlifetimeが呼び出し結果より長くなります。

cancel requestを発行したら、terminal joinでtaskの終了を確認します。その後にbuffer、socket、pool slotをcleanupします。cancel requestを発行した瞬間をcancellation完了とはみなしません。cleanupが遅れる場合も、どのtaskとresourceが残っているかを観測できるようにします。

body read途中でcancelされたconnectionは、message境界が確定していない可能性があります。残りのbodyを安全にdrainできるなら再利用できますが、framing不明、残量過大、deadline消費済みならcloseまたはdiscardします。壊れた可能性のあるconnectionをpoolへ戻し、次のrequestへ未読bytesを渡してはいけません。

診断には、入口deadline、失敗stage、各stageの経過時間、cancel発行からterminal joinまでの時間、connection再利用判定を残します。こうして、deadlineを単なる最終timeoutではなく、全段階とcleanupを拘束する共通予算として扱います。

### 8.3 Result unknown

timeoutは「期限までに結果を受け取れなかった」ことを表しますが、「serverが何もしていない」ことは表しません。失敗したphaseによって、分かることと分からないことが変わります。

DNSやconnectの開始前に失敗したなら、request bytesは送っていないと判断しやすい状態です。接続後でも、request writeを始める前なら同様です。一方、write途中で切れた場合は、serverがどこまで受信したか分かりません。requestを全量送った後、response待ちでtimeoutした場合は、serverが受理・commitし、responseだけ失われた可能性があります。

この違いをすべて一種類の`Timeout`へ潰すと、callerは「もう一度送ればよい」と誤って判断しかねません。作成や決済などnon-idempotentな操作では、同じrequestの再送が二重実行を起こし得ます。結果が観測できない状態を、失敗結果そのものと同一視しません。

error metadataには、少なくとも次の判断材料を含めます。

- 失敗したphase
- request bytesを送信開始したか、および既知の送信量
- methodまたはoperationのidempotency情報
- idempotency keyやoperation IDの参照
- 結果照会に使えるstatus inquiry URLまたは手順
- response statusを確定できたか

`bytes sent = 0`でも、buffering層と実際のnetwork送信の意味が一致するかを確認します。application bufferへ書かなかったのか、socketへ渡さなかったのか、peerへ届かなかったのかは別です。metadataの各fieldが何を観測した値かを契約で固定します。

安全なAPIは、`retryable: bool`だけで判断を終えません。再試行には、残りdeadline、試行回数や資源budget、操作のidempotency、bodyの再読可能性、caller policyが必要です。`retryable = true`は「無条件に今すぐ再送せよ」ではなく、前提を満たせば候補にできるという分類です。

serverが`Retry-After`を返しても、その値を無制限に採用しません。待機が入口deadlineを超えるなら再試行できません。異常に大きい値にはclient側上限を適用し、複数callerが同時に再試行しないようjitterや共有rate policyも検討します。serverの助言とcallerのbudgetを両方満たす待機だけを選びます。

結果不明の操作にoperation IDがあるなら、同じ操作を再送する前にstatus inquiryを優先できます。照会でcommit済みと分かれば結果を回収し、未処理と確定できた場合だけpolicyに従って再送します。照会自体も失敗し得るため、unknownを勝手にsuccessやfailureへ変換しません。

呼び出し側へ返すべきなのは、単なる時間切れではなく、「どこまで観測でき、次の行動にどの前提が必要か」です。これにより、networkの曖昧さを危険な自動再試行へ変えずに済みます。

### 8.4 Cancellation and pool

request taskがcancelされたとき、taskを止めることとconnectionをpoolへ戻すことは別の判断です。再利用できるのは、protocolが次のrequestを始められるclean boundaryにあるconnectionだけです。cancel理由ではなく、実際にどこまで送受信したかを確認します。

request bodyの送信途中なら、serverが途中bytesをどう扱ったか、client側からは確定できません。response bodyの受信途中なら、未読bytesがconnection上に残っています。この状態のconnectionをpoolへ戻すと、次の利用者が古いresponseの続きを新しいresponseとして読む可能性があります。安全にdrainできる契約がなければcloseまたはdiscardします。

complete responseをmessage終端まで読み、framingとconnection状態が正常ならpoolへ戻せます。drain量が上限を超える、deadlineが残っていない、またはprotocol violationがある場合は、再利用を諦めます。

cleanupでは、次の三つを別々に完了させます。

1. 実行中I/Oをwakeしてrequest taskをterminal stateへ進める
2. connectionを再利用可能・close・discardのいずれかへ分類する
3. pool slot、waiter登録、bufferなどの資源を一度だけreleaseする

どの分岐でもpool slot releaseを保証します。timeoutやcancel経路で漏らすとpool容量が減り、二重releaseすると実数より多くのslotを発行します。ownershipを一か所に集め、cleanupをidempotentにします。

pool待ち時間も入口deadlineに含めます。waiterを登録する前とwake後にremaining budgetを確認し、期限切れwaiterをqueueから取り除きます。

一つのdestinationやtenantが全slotを占有すると、他のrequestが飢餓状態になります。全体上限に加えてdestination別・tenant別の上限やfair queueを設けます。

waiter queueをunboundedにすると、接続数を制限しても待機taskとmetadataが増え続けます。上限へ達したらadmission rejectまたはbackpressureを入口へ返します。cancellationはtaskの終了通知だけでなく、connection境界と共有資源を次の利用者へ安全に引き渡すまでのprotocolです。

## 9. RetryはPolicyである

retryは、失敗した呼び出しを単純にもう一度実行する機能ではありません。再送してよい失敗か、操作が重複しても安全か、残り時間と負荷に余裕があるかを組み合わせて判断するpolicyです。

この章では、一件のretry判断から待機方法、service全体のbudget、retry stormまで範囲を広げます。成功率だけでなく、追加した負荷と結果不明の危険も同時に測ります。

### 9.1 Retry可能性を分類する

retry可能性は、error categoryだけでは決まりません。同じ失敗をもう一度起こす可能性と、同じoperationをもう一度実行してよいかを別々に調べます。

invalid request、authentication failure、schema violationは、入力やcredentialを変えないまま再送しても通常は直りません。これらはcallerが修正すべき失敗です。自動retryへ回すと、成功しないtrafficを増やし、診断を遅らせます。

connection refused、temporary DNS failure、503、rate limitは、条件が変われば成功する可能性があります。ただし、「一時的に見える」からといって無期限にretryしません。残りdeadline、attempt上限、service budget、serverの待機指示を確認します。

timeoutやresult unknownでは、serverがoperationを受理・commitした可能性があります。idempotency契約やidempotency keyなしに再送すると、二重作成や二重課金を起こし得ます。transport上の再試行可能性と、application effectの重複安全性を組み合わせます。

判断を表にすると、少なくとも次の四分類になります。

- 同じ入力では直らないためretryしない
- 一時的失敗だがbudgetとdeadlineを満たす場合だけretryする
- 結果不明であり、idempotencyまたは結果照会がある場合だけ先へ進む
- policyが判断材料を持たないためcallerへ返す

「retryしない」は永久的失敗だけを意味しません。今回のdeadlineが尽きた、bodyを再読できない、budgetが尽きた、といった現在の実行条件でも停止します。反対にretry候補でも、callerが低遅延を優先するなら即座に失敗を返す選択があります。

error categoryは何が起きたかを示し、operation semanticsは再実行の効果を示します。両方を入力にして初めて、安全なretry policyになります。

### 9.2 Runnable: retry decision

最小のretry判断をpure functionとして切り出します。入力は失敗分類、operationのidempotency、残りdeadlineです。networkやclockを関数内から直接読まないため、同じ入力には同じ判断が返ります。

<!-- book-example: V11-E002 -->
```reml
module Book.V11.RetryPolicy

type Failure = Timeout | Refused | InvalidRequest | ResultUnknown

fn retryable(failure: Failure, idempotent: bool, remaining_ms: int) -> bool {
  if remaining_ms <= 0 then false
  else match failure with
    | Failure.Refused -> true
    | Failure.Timeout -> idempotent
    | Failure.ResultUnknown -> idempotent
    | Failure.InvalidRequest -> false
}

fn main() -> int {
  if retryable(Timeout, true, 200) && !retryable(Timeout, false, 200) then 0 else 1
}
```

`retryable`は、まず`remaining_ms <= 0`を調べます。失敗分類がretry候補でも、時間が残っていなければ`false`です。その後、`Refused`は候補、`InvalidRequest`は停止、`Timeout`と`ResultUnknown`はidempotentなoperationだけ候補にします。

`main`は二つの対照例を一度に確かめます。同じ`Timeout`と200msの残り時間でも、idempotentなら`true`、non-idempotentなら`false`です。終了値0は、この関係が成立したことを示します。timeoutというerror名だけではなく、operation semanticsが判断を変える点が焦点です。

decisionをpureにすると、failure、idempotency、remaining deadlineの組合せをtable testにできます。境界値として0ms、負値、正値を並べ、各`Failure` variantとboolを直積で確認できます。randomなnetwork failureを待たず、policyの分岐漏れを固定入力で再現できます。

ただし、この関数が`true`を返しても、実際のretryを直ちに開始できるとは限りません。この例が表すのは三入力による最小分類です。productionでは、少なくとも次の入力を追加します。

- attempt countとrequestごとの上限
- serviceまたはtenantのglobal retry budget
- 次のbackoffとjitterを待てるremaining deadline
- serverの`Retry-After`
- circuit breakerのstate
- request bodyの再読可能性
- callerが選んだlatency/load policy

これらをpure decisionへ明示的なvalueとして渡せば、production policyも副作用から切り離して検査できます。clock、random source、budget storeの観測結果を引数に変換し、判断と実行を分離します。

`Refused`も無期限にretryしません。接続先が長時間停止している場合、繰り返すほど負荷と待ち時間が増えます。attempt上限、budget、backoff、circuit stateのいずれかで停止します。候補であることと許可が確定したことを区別してください。

実行側は、pure functionが返した判断と、その判断に使った入力snapshotを記録します。後から「なぜretryしたか」を再現でき、policy変更前後の差も比較できます。secretやbody内容を残さず、failure category、idempotency根拠、remaining budget、適用ruleを記録します。

この例はretry policy全体ではなく、判断を値へ閉じ込める最小形です。後続節で待機方法と共有budgetを加え、個別requestのboolをsystem全体の負荷制御へ接続します。

### 9.3 BackoffとJitter

exponential backoffは、attemptが増えるごとに次の待機上限を大きくします。失敗中のserviceへすぐ再接続し続けず、回復する時間を与えるためです。ただし、上限を増やすだけでは、多数のclientのretry時刻が揃ったままになります。

たとえば1,000 clientが同時に失敗し、全員が100ms、200ms、400msと同じ値で待つと、各時刻に再び大きなrequest波が来ます。これがthundering herdです。平均trafficが減っても、瞬間負荷が揃えばserviceの回復を妨げます。

jitterは、計算した待機範囲から実際の待機値を分散して選びます。full jitter、equal jitterなど方式ごとに分布と最小待機時間が異なるため、名前だけでなく計算式をpolicyとして固定します。複数のcomponentが異なる方式を暗黙に使うと、load testとproductionの波形が一致しません。

random sourceは依存として注入します。testではseedまたは値列を固定し、最小値、最大値、attemptごとの範囲、再現性を検査します。productionのrandomnessをそのまま使うtestでは、失敗時の待機系列を再現できません。

待機を決める前にremaining deadlineを確認します。次のbackoffとretry実行に必要な時間が残っていなければ、sleepを始めず停止します。sleep後にもdeadlineを再確認します。scheduler遅延やclock進行により、予定より残り時間が減るためです。

serverが`Retry-After`を返した場合も、client側policyと組み合わせます。値の構文を検証し、異常に大きい値にはclient maximumを適用します。待機すると入口deadlineを超えるならretryしません。serverの指示を尊重することは、callerの時間契約を無視することではありません。

待機中はcancellationを観測できるsleepを使います。cancel済みなのにbackoff満了までtaskを保持すると、不要なwaiter、timer、credential lifetimeが残ります。cancelを受けたら待機を中断し、retry tokenやslotをcleanupしてterminal stateへ進みます。

記録にはattempt、計算上限、選択したjitter、`Retry-After`、remaining deadline、停止理由を残します。これにより、retry間隔が短すぎたのか、server指示で待ったのか、時間不足で停止したのかを区別できます。

### 9.4 Retry budget

requestごとのmax attemptsは、一件が暴走するのを止めます。しかし、大量のoriginal requestが同時に一回ずつretryすれば、service全体には大きな追加trafficが発生します。個別上限だけでは、集団としてのretry量を制御できません。

そこでservice、destination、tenantなど共有範囲ごとにretry budgetを持ちます。retryを始める前にtokenを取得し、取得できなければoriginal failureをcallerへ返します。budgetの目的は、障害時にもoriginal trafficが処理能力を得られるよう、retry trafficの占有率を制限することです。

tokenの補充方法、上限、共有範囲をpolicyとして固定します。一つのdestinationの障害が他のdestinationのretry余地を奪わないよう、必要に応じて階層的なbudgetを使います。

budget判定はdeadlineやidempotency判定の代わりではありません。tokenがあっても、結果不明のnon-idempotent operationは再送できません。反対に安全なoperationでも、tokenがなければsystem保護のため停止します。operation safetyとload admissionを別のgateとして通します。

metricsはoriginal attempt、retry attempt、success after retry、attempt exhausted、result unknown、budget rejectedを分けます。成功数だけでなく、追加したloadとbudgetが拒否したloadを測ります。

circuit breakerは、選択したfailure率が閾値を超えたとき、新規operationを一時的にfast failします。開いたcircuitは新規送信の可否、retry budgetは追加送信量を制御します。

failure率へ含めるcategoryも固定します。business ruleによるrejectやinvalid requestをtransport/service availability failureへ混ぜると、正常に拒否しているserviceを障害扱いしてcircuitを開いてしまいます。timeout、connection failure、対象statusなど、availabilityを示す分類だけをpolicyに従って数えます。

回復確認ではhalf-open stateでboundedな少数のprobeだけを許可します。全waiterを一斉に解放せず、probeにもdeadlineとbudgetを適用します。

共有するbudgetとcircuit stateは更新の原子性を保ちます。判断時のtoken残量、state、拒否理由を記録し、障害後に負荷配分を再構成できるようにします。

### 9.5 Retry storm walkthrough

あるserverが過負荷になり、同時に1,000 clientへ503を返したとします。clientが全員「一時的失敗だから100ms後にretryする」と決めると、100ms後に1,000件の第二波が到着します。serverが回復を始めていても、この波で再び過負荷になります。

各clientが0〜100msのjitterを選べば、到着時刻は分散します。しかし、1,000件を再送する総量は変わりません。jitterは瞬間的な同期を崩し、retry budgetは追加量そのものを制限します。片方だけで両方の問題を解決したことにはなりません。

gatewayが共有retry tokenを持つ構成を考えます。503を受けたrequestすべてへtokenを配らず、remaining deadline、idempotency、attempt ordinal、caller priorityの条件を満たす一部だけを候補にします。tokenを得られないrequestは、待ち行列へ無制限に残さずbudget rejectionとしてcallerへ返します。

時系列は次のようになります。

1. 1,000件のoriginal requestが503を受ける
2. 各clientがretry safetyとremaining deadlineを判定する
3. gatewayの共有budgetが候補数を絞る
4. tokenを得たrequestだけがjitter付きbackoffを待つ
5. sleep後にdeadline、circuit state、tokenの有効性を再確認する
6. 引き続き条件を満たすrequestだけを再送する

serverは`Retry-After`とload signalを返し、client側の分散を助けられます。ただしgatewayは値を検証し、client maximumとdeadlineを適用します。server指示が欠けていても、即時一斉retryへ戻りません。

回復後にも別の危険があります。障害中に溜まった古いrequestを先に処理し続けると、fresh trafficが遅れ、利用者には障害が長引いて見えます。queue itemへage limitを設け、deadline切れや古すぎるretryを破棄します。fairness policyに従ってfresh traffic用の容量を確保します。

観測では、original rate、retry candidate数、budget許可・拒否、jitter後の到着分布、503率、queue age、success after retryを分けます。retry成功数だけを見ていると、追加loadが回復を遅らせた時間を見落とします。

このwalkthroughの結論は、retryを「信頼性を上げる無料の処理」と考えないことです。retryは成功機会と同時に追加loadを作ります。安全性、時間、分散、共有budget、queue ageを一つのpolicyとして設計したときだけ、障害を増幅せず回復を助けられます。

## 10. Idempotency

idempotencyは、「同じrequestをもう一度送ったら安全そうだ」という印象ではありません。同じoperationを重ねたときに、どの観測可能なeffectを一回分へ収束させるかという契約です。

この章では、operationの性質をkey付きprotocolへ落とし込みます。keyの保存、同時duplicateの所有、期限、回復範囲を追い、exactly-onceという表現を保証可能なscopeへ分解します。

### 10.1 Mathematical propertyとoperation contract

数学的には、operation `f`がidempotentであるとは、同じ入力へ重ねて適用しても`f(f(x)) = f(x)`となる性質です。systemのoperation contractへ使うときは、`x`と等号が何を意味するかを具体化します。

network APIでは、同じrequestを複数回受けた後の観測可能なapplication stateが、一回受けた場合と同じになることを目指します。観測には、主recordだけでなく、課金、在庫、通知、audit event、外部serviceへの送信なども含まれます。database rowだけ同じでも、メールを二通送ればoperation全体はidempotentとは言えません。

HTTP method名は設計上の手掛かりですが、実装のeffectを自動では保証しません。GETが隠れた課金や削除を行う実装なら、methodの一般的意味に反します。PUTでも、同じrepresentationの適用ごとに新しい通知を無条件に送るなら、外部観測は重複します。

`PUT /resource/id`は、callerが資源IDと完全なrepresentationを指定し、同じ内容へ置換するcontractならidempotentにしやすい例です。ただしversion更新時刻やevent発行をどう観測するかは別途決めます。二回目をno-opにするのか、同じresultを返すのかを固定します。

`POST /charges`は、keyなしで同じpayloadを二回送れば二つのchargeを作る可能性があります。payloadが同じだからといって、同じoperationとは限りません。同額の別購入を区別できないため、payload hashだけを恒久的な重複排除keyにはできません。

idempotency keyは、callerが「これは前回と同じ論理operationである」と示す識別子です。serverはkeyだけでなくcaller scopeとrequest fingerprintを結び付けます。同じkey・同じfingerprintなら保存済みresultを再利用し、同じkey・異なるfingerprintならconflictにします。

したがって、idempotencyはmethodのラベルでも、単なるduplicate requestの検出でもありません。保証scope、観測対象、同一operationの識別、保存期間を定めたapplication contractです。何が一回分へ収束するかを列挙してから、key storageを設計します。

### 10.2 Idempotency key storage

serverはidempotency keyだけを保存するのではありません。keyがどの論理operationを表し、現在どの状態で、duplicateへ何を返すかをoperation recordとして保持します。

recordには少なくとも次を含めます。

- idempotency keyとcaller scope
- methodやpathを含むrequest fingerprint
- `in-progress`、`completed`、`failed`などのstate
- 確定したresponseまたは結果参照
- 作成時刻、有効期限、recovery用のversion

caller scopeはtenantや認証主体の境界です。scopeを省くと、異なるcallerの同じkeyを衝突させ、保存結果やkeyの存在を漏らす可能性があります。

request fingerprintは、同じkeyが同じoperation内容にだけ使われたことを確かめます。method、target、意味のあるheader、body hashなど、同一性に必要な要素を固定します。

同じscope・key・fingerprintで`completed`なら、保存済みresponseまたは結果参照を返します。同じkeyでfingerprintが異なる場合はconflictです。以前のresponseを黙って返すと、clientのkey再利用bugや意図的なpayload差し替えを隠します。診断にはfield値そのものではなく、fingerprint mismatchを示します。

key登録とbusiness commitのatomicityが重要です。business changeをcommitした後、key recordの保存前にprocessが停止すると、effectは存在するのにdedup記録がないgapができます。clientがretryすると同じeffectをもう一度作り得ます。

同じdatabase transactionへoperation recordとbusiness changeを入れられるなら、両方を一緒にcommitします。外部serviceや別storageを含み一つのtransactionへ入らない場合は、outbox、operation log、sagaなどで未完了stateをrecovery可能にします。「順番に二回保存する」だけではfailure gapを閉じられません。

response保存にも上限とprivacy policyを設けます。大きなbodyやsecretを複製せず、結果IDと再構成情報を保存する方法もあります。

keyには有効期限を設けます。永久保存は容量を増やし続けますが、期限を短くすると遅いretryを重複排除できません。clientへ期限を伝え、expiry後の同じkeyは新operationになり得ることを明示します。serverが期限を延長する条件や、completed recordをいつ削除できるかも固定します。

観測にはkeyのhash、scope ID、state遷移、fingerprint一致、expiry・recovery結果を残し、raw keyやpayloadをlogへ出しません。key storageはeffectと返却結果をfailure越しに結ぶ永続protocolです。

### 10.3 In-progress duplicate

最初のrequestが`in-progress`の間に、同じscope・key・fingerprintのduplicateが到着することがあります。この時点では保存済みresultがまだないため、`completed` duplicateと同じ応答はできません。

protocolには、少なくとも三つの選択があります。

- 最初のoperation完了までduplicateを待たせ、同じresultを返す
- 202とstatus locationを返し、callerに後から照会させる
- `in-progress` conflictとして返し、retry条件を伝える

選択はoperation時間、callerのdeadline、status APIの有無で決めます。待機方式でもduplicateごとにbusiness operationを開始せず、waiterのcancelとsingle ownerのcancelを分けます。

operation recordの状態遷移をcompare-and-setやtransactionで所有し、一つのworkerだけをownerにします。二つのworkerが同時に`in-progress`を取得すると、idempotency keyがあってもeffectを二重実行します。duplicate側はownerにならず、recordのresultまたはstatusを観測します。

worker crashへ備えてleaseを持たせても、期限だけを見て別workerを開始しません。fencing tokenやversionで古いownerのcommitを拒否します。lease expiryは旧effectが存在しない証明ではありません。

recovery workerはrecordとbusiness stateを照合します。commit済みならresultを再構成し、未実行と確定できれば再開します。外部effectが不明なら再実行せず`unknown`へ移します。

duplicate waiterにも上限を設け、超過時はstatus locationまたはadmission rejectへ切り替えます。`in-progress` duplicateの核心は、同じresultを返すことより先に、business effectの実行ownerを一つに保つことです。

### 10.4 Exactly-onceという表現

network上では、requestやresponseが失われ、timeout時にpeerの状態を確定できません。そのため、messageを物理的に一度だけ配送するという意味のexactly-onceを、一般のnetwork deliveryに対して単純に約束するのは困難です。

再送しなければlossを回復できず、再送すればduplicateが届く可能性があります。network層だけで両方を消したとは言えません。

実用上は、複数の契約を組み合わせます。

- at-least-once deliveryで必要な再送を行う
- operation IDまたはidempotency keyで同じ論理operationを識別する
- deduplication recordでduplicateを同じresultへ対応付ける
- business changeとoperation recordをtransactionまたはrecovery protocolで結ぶ
- 外部effectにも同じIDを伝え、各境界で重複を抑える

この組合せで、定めたscope内のeffectを一回分へ収束させます。これはpacketの一回配送ではなく、「このoperationの課金effectを保存期間内で一回にする」保証です。

scope外のeffectには別契約が必要です。database commit後のメール送信にはoutboxとconsumer側dedupを使い、境界を越えてoperation IDを追跡します。それでも外部providerの契約を越えた保証はできません。

「exactly-once相当」と書くなら、少なくとも次を明記します。

- 一回に収束させるobservable effect
- 同じoperationを識別するscopeとfingerprint
- dedup recordの保存期間
- in-progress、crash、partitionからのrecovery
- 外部systemへ保証を延ばす条件
- 期限後や状態不明時に保証しないこと

key expiry、dedup recordの欠損、長いpartition後のretryは保証境界を越え得ます。「at-least-once deliveryを受け、key有効期間内はtransactional dedupによりcharge effectを一回へ収束させる」のようにmechanismとscopeを書けば、試験条件を具体化できます。

## 11. Transaction境界

transactionは、複数のstorage変更を一つのcommit判断へ束ねます。しかし、network response、外部service、emailまで自動的に巻き戻す仕組みではありません。

この章では、domainが要求するatomicityをadapterへ渡し、state、unit of work、rollback、migration証拠の境界を追います。storage outcomeとclientが観測したoutcomeを分けることが中心です。

### 11.1 Transactionの役割

transactionは、複数のstorage変更を一つのcommitまたはrollback判断へ束ねます。途中の変更だけが外から見える状態を避け、domain invariantを保った単位で公開するために使います。

たとえばsession作成とidempotency result保存が別々に公開されると、sessionだけcommitされ、duplicateを識別するrecordがない状態が生じます。domain use caseは「sessionとidempotency resultを同時に公開する」と要求します。具体的なdatabase adapterがその要求を`begin`、変更、`commit`、失敗時の`rollback`へ写します。

domain modelへSQL connectionやrow lockを漏らしません。domainは同じunitにまとめる変更を表し、adapterがdatabase mechanismを所有します。

transactionの性質はatomicityだけではありません。

- atomicity: 変更群をまとめてcommitまたはrollbackする
- consistency: domain/database invariantを保つ
- isolation: 同時transactionから途中状態をどう隠すか
- durability: commit済み変更を障害後も保持する範囲

これらは一つのswitchではなく、isolation level、constraint、replication、acknowledgement条件に依存します。use caseが防ぐべきanomalyを明示します。

commitにも観測のずれがあります。databaseがcommitを完了した後、success responseがclientへ届く前にconnectionが切れると、storageはcommit済みですがclientはtimeoutを受けます。client/network outcomeは「結果を観測できなかった」、storage outcomeは「commit済み」です。timeoutをrollback済みや未実行と読み替えてはいけません。

result unknownへ備え、transactionまたはoperation IDで状態を照会できるようにします。idempotency recordとbusiness stateを同じcommitに含め、responseの再送とeffectの再実行を分けます。

rollbackはtransaction内の未commitのstorage変更を対象にし、外部serviceやemailは境界外です。transaction境界とはdatabase APIの呼出し範囲ではなく、domainが同時公開を必要とする変更と、結果を確定できる観測範囲です。

### 11.2 Runnable: transaction state

transactionの最小state modelをpure functionで表します。databaseへ接続する例ではなく、どの入力stateからterminal stateへ遷移できるかを検査する教材です。

<!-- book-example: V11-E003 -->
```reml
module Book.V11.TransactionState

type TxState = Idle | Active | Committed | RolledBack

fn commit(state: TxState) -> TxState {
  match state with | TxState.Active -> Committed | other -> other
}

fn rollback(state: TxState) -> TxState {
  match state with | TxState.Active -> RolledBack | other -> other
}

fn main() -> int {
  match commit(Active) with | TxState.Committed -> 0 | _ -> 1
}
```

`TxState`には`Idle`、`Active`、`Committed`、`RolledBack`があります。`commit`は`Active`だけを`Committed`へ進め、その他のstateはそのまま返します。`rollback`も`Active`だけを`RolledBack`へ進めます。

`Committed`と`RolledBack`はterminalです。commit後のrollbackやrollback後のcommitでstateは変わらず、二回目の操作を新しい成功として数えません。

`main`は`commit(Active)`が`Committed`になることをmatchし、成立すれば0を返します。この実行が証明するのはpure state transitionです。databaseへ`COMMIT`を送り、durabilityやisolationを確認した証拠ではありません。

正常な遷移は`Active -> Committed`と`Active -> RolledBack`です。他のstateへの操作は現在のmodelでは入力を保ちますが、productionではinvalid transitionを明示的なerrorにする選択肢があります。

実際のtransactionには、呼出し結果だけではstorage outcomeを確定できないstateがあります。commit request送信後にconnectionが切れれば、databaseがcommitしたか不明です。これを`RolledBack`へ落とさず`CommitUnknown`として表し、transaction IDまたはoperation IDで照会します。

production modelには、必要に応じて次を加えます。

- `CommitUnknown`: commit outcomeを観測できない
- `RollbackFailed`: rollback自体が失敗した
- `Aborted`: databaseまたはruntimeがtransactionを中止した
- `Expired`: transaction lifetimeやleaseを超えた

callerの次の行動が異なる境界をstateにします。`CommitUnknown`ではrollbackや再実行をせず照会し、`RollbackFailed`ではprimary failureにcleanup failureを併記します。

複数taskがcommitとrollbackを同時発行しないよう、handleをsingle ownerにするか遷移をatomicにします。terminal確定後はresourceを一度だけreleaseします。

table testでは全stateへ両関数を適用し、正常遷移とterminal不変性を確認できます。pure modelはdriver実装より先にstate machineを合意する道具です。

### 11.3 Unit of Work

application層はrepository interfaceを通じて変更をstageし、unit of workが一つのtransaction lifetimeを所有します。use caseは複数repositoryを呼べますが、commit判断は外側のunit of workへ集めます。

たとえばsession recordとidempotency resultを別repositoryで保存するとします。各repository methodが内部で勝手にcommitすると、最初の保存成功後に二つ目が失敗したとき、片方だけが公開されます。同じdomain invariantを構成する変更は、一つのunit of workでまとめます。

責任を並べると次のようになります。

- application use case: 同時に成功させるdomain変更を決める
- repository: transaction contextを使って変更をstageする
- unit of work: begin、commit、rollback、resource cleanupを一度だけ所有する
- adapter: driverの具体APIとerrorを変換する

API形状にかかわらず、repositoryごとに隠れたcommitをせず、同じuse case内のtransaction ownerを一つにします。

一方、transactionを長く保持しすぎても問題です。transaction内でremote HTTP callや人の入力を待つと、row lock、connection、snapshotを保持し続け、contentionやdeadlock retryが増えます。入口deadlineが長いからといって、database transactionも同じ長さにしません。

remote callをtransaction前へ移しても、remote effect後にlocal commitが失敗するgapは残ります。このgapはsagaまたはcompensationで扱います。

commit後に送るeventについては、outbox recordをbusiness changeと同じtransactionへ書きます。別workerが配送し、consumerはevent IDでdedupします。outboxは一回配送を保証するものではなく、commit済みeventを失わず再送可能にする仕組みです。

remote serviceをlocal transactionに見せかけません。distributed transactionを使わないならsaga、compensation、result unknownを明示します。

commit outcomeが不明ならrollback済みにせず、operation IDで照会できる状態へ渡します。resourceは全経路で一度だけreleaseします。

unit of workの境界は、コード上の便利なwrapperではありません。domain invariantを一緒にcommitする範囲と、lockを保持してよい時間を一致させ、remote effectを別protocolへ引き渡す設計単位です。

### 11.4 Rollbackの限界

rollbackが戻せるのは、transactionの管理下にあり、まだcommitされていないstorage変更です。送信済みemail、remote serviceへ届いたrequest、書き出した外部file、利用者がすでに見た通知は、自動的には戻りません。

境界を無視すると、rowは消えたのに課金だけ残るなどの不整合が生じます。local transaction外のeffectは別protocolで回復します。

不可逆またはremoteなeffectをcommit後へ遅らせられる場合、outboxを使います。business changeと「送るべきevent」を同じtransactionへ保存し、commit後にworkerが配送します。rollbackされたtransactionのoutbox recordは公開されないため、未commit effectを送らずに済みます。

outbox送信もduplicateし得るため、consumerはevent IDでdedupします。outboxはremote effectのrollbackではなく、commit済みintentを失わず配送する仕組みです。

外部effectが起きた場合のcompensationはundoではありません。在庫取消しや返金という新しいbusiness operationであり、それ自体も失敗し得ます。

rollback呼出し自体も失敗します。primary operation errorを捨てず、rollback failureをsecondary errorとして併記します。storage outcomeを確定できないほどの失敗なら、transactionを`in-doubt`へ昇格し、接続をpoolへ戻さず調査・recovery対象にします。

特にcommit request後のconnection lossでは、databaseがcommitした可能性があります。この状態で「errorだったからrollback」と盲目的に呼んでも、別connectionのrollbackで既存commitは消えません。transaction IDやoperation IDで状態を照会し、commit済みならresultを回収します。

cancel時もtask停止とrollback完了を分け、connection処分まで待ちます。rollbackを万能な復元操作とせず、local storage、remote effect、business compensationの境界を明示します。

### 11.5 Compile-fail: migration data type

migration検証では、old data、new data、Schemaが同じdata typeを扱う必要があります。この負例は、その対応が崩れたときにcompilerがどこで止めるかを示します。

<!-- book-example: V11-F004 -->
```reml
module Book.V11.MigrationDataType

use std.db.migration as Migration
use std.encode.schema as Schema

fn schema() -> Schema<string> = Schema.schema("Session", _builder => ())

fn main() -> int {
  let _ = Migration.verify_migration("old", 1, schema())
  0
}
```

`schema()`の返却型は`Schema<string>`です。`Migration.verify_migration`へ渡すold/new dataも、この型変数に対応する`string`でなければなりません。しかし例ではold dataに`"old"`、new dataに`1`を渡しています。`int`と`string`を同じmigration data typeとして扱えないため、結果は`type.mismatch`です。

停止位置はmigration実行前です。compilerはbackupを読んだりschema differenceを計算したりする前に、引数型と`Schema<string>`の対応が崩れていることを検出します。runtime validationへ進まないので、path、data内容、migration planの妥当性をこの例で確認したことにはなりません。

この型制約は、異なるrepresentationを誤って比較する事故を防ぎます。たとえば旧sessionを文字列fixture、新sessionを整数versionとして渡し、偶然の文字列化で一致判定するような経路を許しません。型変換が必要なら、明示的なdecodeまたはmigration stepとして表します。

一方、公開型schemeがgenericに見えることと、current runtime bridgeがすべての型引数で動くことは別です。current native verify laneは、generic全面の実行証拠ではなく、`Schema<string>`のequality/mismatchに限定されています。

したがって、証拠を二段階に分けます。

- compile-fail: `Schema<string>`と`int`の不一致を`type.mismatch`で拒否する
- native verify lane: 選択したString fixtureの一致・不一致をruntimeで分類する

この二つから、任意record、nested collection、binary dataのgeneric migrationが実動すると推論しません。型schemeはAPIが目指す関係を示し、runtime laneは現在固定されている実行範囲を示します。

readerが確認すべきなのは「compileしたか」だけではありません。どの型関係をcompilerが証明し、どの具体fixtureをruntimeが実行し、どの型がまだ未検証かを分けます。これにより、型安全性の負例を実装範囲の過大な証拠へ変えずに済みます。

### 11.6 Current migration evidence

current migration evidenceは役割の異なるlaneへ分かれます。各laneが固定入力と期待結果を持ちます。

planning laneはempty、field added、removed、changedを分類します。実dataの書換えやtransaction commitの試験ではありません。

verify laneは`Schema<string>`のequality/mismatchを分類します。任意の型引数やnested dataの実行証拠にはしません。

backup/rollback laneは`string` の往復とinvalid pathを扱います。名前にrollbackがあってもdatabase transactionや外部effectの復元証明ではありません。

後ろの二つのlaneでは、`experimental_migration`付きruntime staticlibの再buildがlink contractです。featureなしの古いartifactでは必要symbolがなく、source成功だけでは実行証拠になりません。

証拠の読み方を表すと、次の境界になります。

- planning: schema change categoryの選択fixture
- verify: `Schema<string>` equality/mismatchのnative fixed lane
- backup/rollback: `string` の往復とinvalid pathのnative fixed lane
- compile-fail: migration data type mismatchの拒否

これらからSQL atomicity、concurrent isolation、lock、crash recoveryが完成したとは言えません。実databaseとfault injectionの別ownerが必要です。

本巻ではmigration APIをschema changeの運用境界として使い、一般transactionはstate modelとして説明します。migration evidenceでtransaction engineの空白を埋めません。

## 12. Schema Migration

稼働中systemのschemaは、一瞬で旧版から新版へ置き換わりません。old/new application、既存data、backfill workerが共存する期間を安全に通過させる必要があります。

この章では、expand/contractの各phaseをmigration plan、backup、verificationへ接続します。最後にrequired field追加を、rollback可能なcheckpoint付き時間線として追います。

### 12.1 Expand and Contract

online systemでは、deploy中にold/new applicationが同時に動きます。field名を一度に変更してold fieldを削除すると、old writerやreaderが新schemaを扱えません。expand and contractは、両versionが読める中間状態を意図的に作る方法です。

`name`を`display_name`へ変える場合、最初にnew fieldをoptionalで追加します。old applicationは`name`を使い、new applicationはnew field欠損時のfallbackを持ちます。

次にwriterをdual-writeへ変え、両fieldを同じstorage transactionでcommitします。独立した二回のwriteではpartial failureが生じます。

既存dataはcheckpoint付きbounded batchでbackfillします。条件付きwriteを使い、新しい値を古いbackfillで上書きしません。

backfill後にmissing/mismatchを確認してnew readerへ切り替えます。workerやbatch jobを含むold applicationが消えるまでold fieldを削除しません。

contract phaseではold writeを止め、参照の不在、backup、restore drillを確認してfieldを削除します。

各phaseにはcompatibility oracleとrollback pointを置きます。

- expand前: old schemaへ戻せる
- optional field追加後: old applicationが動く
- dual-write中: old/new値が一致する
- backfill中: checkpointから再開できる
- new reader切替後: old readerへ戻してもdataを読める
- contract後: restore手順なしにはold fieldへ戻れない

rollback時もnew fieldを消すとは限りません。old applicationがunknown fieldを無視できるなら、dataを残してexpand状態へ戻せます。

schema versionに加え、phase、checkpoint、missing/mismatch、writer/reader versionを観測します。安全性は共存中の読み書き契約とphase完了証拠で決まります。

### 12.2 Migration plan

migration planは、schema diffを実行可能なstageと停止条件へ変換するartifactです。最初にfieldやconstraintの変更をadded、removed、changedへ分類します。ただし分類名だけでriskを決めず、既存dataと稼働中applicationへのeffectを評価します。

たとえばrequired field追加は、既存rowに値がないため、default、optional expand、backfillのいずれもなければ危険です。type narrowingでは、新しい範囲から外れる既存値を先にscanします。descriptionだけの変更とdata type変更を同じ`changed` riskとして扱いません。

各changeについて、少なくとも次を見積もります。

- 対象row数と読み書きbytes
- lockの種類と保持時間
- online実行可能性とdowntime
- application version間のcompatibility
- backup/restore時間と必要key
- backfill batch、rate、checkpoint
- rollback可能な最後のstage

estimateには観測日時を残し、実行直前に再計測します。許容差を超えたらapprovalへ戻します。

planは実行そのものではありません。review/approval、backup、precondition、execution、verify、cutover、cleanupへ分け、各stageにentry/exit conditionとownerを持たせます。

dry run artifactへ差分、対象件数、予想lock、source/target fingerprintを保存します。実行直前にcurrent schemaと一致しなければ停止します。

approvalは対象artifact versionとriskを記録し、plan変更後に古いapprovalを再利用しません。

preconditionにはbackup、restore key、replica lag、free space、old client不在を含めます。実行中もlock wait、error rate、progressを監視します。

verify後も観測期間とrollback windowを満たしてからcleanupします。migration planは変更を進める証拠と止める条件を共有するprotocolです。

### 12.3 Backupとrestore

backup commandが成功し、bytesを書いたことだけではrestore可能性を証明できません。artifactを読めること、対象data/schema versionと対応すること、復号keyが利用できること、必要時間内に戻せることを確認します。

backup handleにはlocation、checksum、schema version、created time、retention、key referenceを持たせ、secret key自体は入れません。

checksumを検証し、restore drillで隔離環境へ復元します。row count、constraint、代表query、application compatibilityまで確かめます。

migration前backupにはcutoverとの対応が必要です。concurrent writeがあるsystemでは、backup時点とmigration開始時点の間にもdataが変わります。snapshot consistency、write pause、log replayなどにより、どの時点へ復元できるかを明示します。単に「直前backup」と呼ばずrecovery pointを記録します。

retentionはrollback windowと合わせ、観測期間中にartifactを失わないようにします。

restore時間がSLOを超えるなら復旧計画は成立しません。所要時間を測り、RPO/RTOへ対応付けます。

current narrow backup/rollback laneが証明するのは、String payloadのroundtripとinvalid path分類です。選択fixtureを保存し、読み戻し、元のStringと比較できる範囲です。

そこからproduction volume、concurrent write、incremental chain、encryptionを推論しません。narrow laneはAPI経路の証拠であり、production disaster recoveryの完成証拠ではありません。backupを「作成済み」ではなく、指定scopeで復元を実証したartifactとして扱います。

### 12.4 Verification

verificationは「migration commandがexit 0だった」ことではありません。移行後のdataがdomain invariantとcompatibility contractを満たすかを、複数のoracleで確かめます。

row count、key set、missing、constraint、aggregate、sample/full checksumを比較します。一つのcountだけでは値の入替えを検出できません。

byte equalityが適切とは限りません。JSON field順やUnicode normalizationが違っても意味が同じ場合があります。migrationごとにsemantic equalityを定義します。

verificationは段階化します。

- batchごとの局所検査で早期に停止する
- backfill完了後に全体aggregateを比較する
- reader切替後にapplication queryとerror rateを観測する
- contract前にold reader/writer不在を確認する

oracleにはschema fingerprint、query、許容差、結果を残します。古いqueryでnew fieldを未検査のままpassさせません。

failure後の行動も決めます。new writes開始後の単純restoreは新dataを失うため、write pause、dual-write継続、forward fixなどをphaseごとに選びます。

concurrent writeがある場合はsnapshot、watermark、change logで比較範囲を閉じます。

checksum timeoutやpartition欠損は`inconclusive`として停止します。verificationは次phaseへ進むための証拠です。

### 12.5 Walkthrough 4: required field追加

Sessionへ`owner_id: string`をrequired fieldとして追加します。現在のrowには値がなく、old applicationもfieldを知りません。最初からrequired constraintを有効にすると既存rowがinvalidになり、old writerのinsertも失敗します。

phase 0でrow数、owner不明row、old version、backup、migration fingerprintを確認します。

phase 1で`owner_id`をoptionalとして追加し、old applicationのcompatibilityを確認します。new readerは欠損時のfallbackを持ちます。

phase 2でnew writerが`owner_id`を書き込みます。old writerの停止前はmissing rowが増え得るため、constraintへ進みません。

phase 3でbounded batch backfillを行います。transactionとcheckpointを持ち、`owner_id IS NULL`などの条件付きwriteを用いてnew valueを上書きしません。

外部directoryを使う場合は、transactionの外でdeadlineを付けて取得し、timeoutしたrowを未完了として残します。

各batchでprocessed、updated、missing-source、failedを数え、全件走査後もmissing countを独立したqueryで確認します。

phase 4でmissingゼロ、参照整合性、sample equalityをverifyし、new readerを段階的に有効化します。問題発生時はreaderを戻し、backfill dataは残します。

phase 5で全writerの対応、old trafficの不在、rollback windowを確認し、required constraintを有効化します。

途中でfailureが起きた場合はcheckpointから再開しますが、planやsource fingerprintが変わっていればdry runへ戻ります。

rollback時もnew fieldを消さず、old applicationが無視できるexpand状態へ戻せます。constraint後にold writerへ戻す条件は別に確認します。

このwalkthroughの完了条件はDDLの成功ではありません。missingゼロ、writer/reader互換、checkpoint回復、constraint有効化、観測期間を満たしたことです。required field追加を単一のcommandではなく、証拠付きphaseの連鎖として扱います。

## 13. Loopback TestとFailure Injection

network failureは、偶然起きるまで待つのではなく、停止位置を選んで再現します。ただしfakeだけでは実socketやruntime bridgeを、loopbackだけではinternet経路を証明できません。

この章ではtest pyramidごとのclaimを分け、loopback harnessの起動・終了契約、failure server、timeout、retry、transaction failureのoracleを設計します。

### 13.1 Test pyramid

test pyramidは、上ほど価値が高いという順位ではありません。速さ、決定性、実装忠実度が異なるlevelを組み合わせ、各failureを最も狭く再現できる場所で検査します。

codec/property testはnetworkを使わず、bytesとvalueの対応を大量に試します。境界長、壊れた入力、roundtrip性を速く確認できますが、socketやruntime bridgeは通りません。

protocol state machine testはfake transportとcontrolled schedulerを使います。partial read、reorder、timeout、cancelなどの順序を意図どおり作れます。実時間やOS schedulerの偶然に頼らず、同じseedとscriptで再現できます。

loopback integrationは実socketをbindし、runtime bridge、address、accept/connect、read/write、cleanupを確認します。同じhost内なので、internet routing、external DNS、public TLS certificate、proxy、firewallの完全な証拠ではありません。

external service E2Eは実環境との接続を確認しますが、環境変動、rate limit、credential、第三者障害の影響を受けます。数を絞り、failure injectionの主ownerにはしません。外部でしか検証できない契約だけを置きます。

一つのscenarioを複数levelに重複配置する場合もclaimを変えます。たとえばtimeoutは、fake levelでdeadline分岐、loopbackでblocked socketのwake、externalで実providerのSLO観測を担当します。すべてを「timeout test」と一括しません。

台帳にはtest ID、level、入力制御、oracle、証明するclaim、証明しない範囲、ownerを記録します。上位levelがpassしたことを理由に下位の分岐testを削らず、下位levelの網羅を理由に実integrationを省きません。

pyramidの目的はtest件数の形を整えることではなく、失敗を決定的に再現しながら、必要な実境界まで段階的に証拠を伸ばすことです。

### 13.2 Loopback harness

loopback harnessはserver/helperの起動、ready、終了、cleanupまでを一つのtestとして所有します。

helperはbind後にready signalを出し、clientはそれを待ちます。固定sleepではCIの負荷によってclientが先行し、setup raceになります。

OSのephemeral portをhelperからclientへ渡します。固定portを使う場合は、並列実行時の衝突や残存socketとの衝突を管理します。

ready待ちにもtimeoutを置き、helper crashをsetup failureとして分類します。

実行後は両processのexitを待ちます。applicationが0で終了しても、helperのpayload assertが失敗すればpassではありません。

failure時も子processをterminate/joinし、socketをcleanupします。残存processは後続testで偽の結果を生みます。

current fixed pipelineでは、TCP accept/connect/holdとUDP send/receiveのhelperがruntime境界のownerです。helperのexit 0、期待するpayload、applicationのexitをacceptanceに含めます。固定scenarioの合格を、任意のconcurrency、public internet、全socket optionへ広げません。

loopback oracleはclientの結果だけでなく、peerの観測と両端のcleanupも含みます。

### 13.3 Failure server

failure serverは、正常なpeerを不安定に動かすのではなく、選択したprotocol違反や停止位置をscriptどおりに返します。一つのfixtureに一つのprimary failureを置き、期待するerror layerを安定させます。

HTTP fixtureには、たとえば次を用意します。

- status lineを欠落させる
- colonのないmalformed headerを返す
- strictに一値であるheaderを重複させる
- Content-Lengthより短いbodyでcloseする
- headerまたはbodyの途中でreadを停止する
- body上限を超えるbytesを返す
- 同じURL群でredirect loopを作る

malformed headerとtruncated bodyを混ぜるとbody oracleへ到達しません。scenario、入力bytes、expected stageを一対一にします。

TCP fixtureではaccept直後のclose、partial frame後のclose、read/writeの停止をscript化し、EOF、partial decode、backpressureを分けます。

UDP fixtureはdrop、duplicate、reorder、corruptをseed付きscheduleで固定し、同じ配送順を再現します。

slow fixtureはstage到達signal後に停止し、setup遅延をsubject timeoutと誤認しません。

helper crashはsetup errorです。applicationが期待するerrorでも、helperのexitが不正ならpassにしません。

oracleには到達stage、bytes、未実行decoder、connection処分を含めます。意図した境界で止まり、危険な後続処理へ進まないことを証明します。

### 13.4 Timeout test

timeout testには、subjectが期限どおりに停止することと、test harness自体がhangしないことという二つの観点があります。この二つは別のclock、値、errorとして扱います。

protocol logicでは、fake clock/transportで時間を進め、remaining budget、deadline分岐、cancel cleanupを決定的にassertします。

virtual clockはOS socket readinessを証明できません。loopbackでは実socketを止め、cancel/closeでtaskが戻ることを確認します。

test全体には余裕のあるwall-clock watchdogを置きます。subject timeoutと同値にせず、期待されるerrorを観測する前にkillされるのを避けます。

subject oracleは`DeadlineExceeded`、stage、task terminal、resource releaseです。watchdog発火はinfrastructure failureです。

deadline後にI/Oが残らないことを確認します。timeout/cancel競合はcontrolled orderingで別caseにします。

厳密な分岐はfake levelで、integrationではmargin付きの上限を検査します。核心は期限後のterminal stateとcleanupです。

### 13.5 Retry test

retry testでは、偶然のnetwork failureではなく、scripted transportでattemptごとの結果を固定します。例としてattempt 1を`Refused`、2を`Timeout`、3を`Success`にし、policyがどの入力から次のattemptを許可したかを追います。

oracleは最終successだけでなく、各attemptのfailure、deadline、backoff、budget、fingerprintです。

同じoperationでは全attemptで同じkeyとfingerprintを使います。attemptごとに新しいkeyを使うと、dedupをすり抜けてしまいます。

fake clockでsleep前後のdeadlineを確認し、次のattemptの時間がなければ、scriptにsuccessが残っていても停止します。

negative caseには少なくとも次を置きます。

- max attemptsまたは共有budget exhausted
- backoff待機中のcancel
- non-idempotentなresult unknown
- 同じkeyでdifferent payloadを送るconflict
- `Retry-After`がdeadlineまたはclient上限を超える
- circuit openで新attemptを拒否する

cancelではsleep taskのterminal、slot release、後続transport未呼出しを確認します。budget rejectionではnetwork callが増えていないことをoracleにします。

scripted transportのclaimはpolicy順序と入力伝播です。実socket cleanupはloopback testへ任せます。

### 13.6 Transaction failure test

transaction failure testは、driver methodが呼ばれたことではなく、failure後のstorage stateとoperation recordをoracleにします。beginからcleanupまでの境界へ一つずつfailure pointを置きます。

代表点は次のとおりです。

- begin前・begin失敗
- write1、write2の前後
- commit request前
- commit処理後・response前
- rollback中
- connection cleanup中

pre-commit failureではrollback後にbusiness changeもidempotency recordも公開されていないことを確認します。write1だけ残るなら、transaction ownershipが分かれています。

commit request前のfailureは未commitと判断できます。一方、commit処理後のresponse lossでは、storageがcommit済みかもしれません。期待結果を単純なrollbackにせず、`CommitUnknown`またはresult unknownとし、transaction/operation IDで照会します。

照会結果がcommit済みなら保存済みresultを返し、business operationを再実行しません。未commitと確定した場合だけretryします。照会も失敗した場合はunknownを保持します。

rollback failureではprimary write errorを捨てません。rollback errorを併記し、storage outcomeを確定できなければ`in-doubt`にします。疑わしいconnectionはpoolへ戻さず破棄します。

failure injectorはpoint名と発火回数を固定します。retryでも再び発火するか、一度だけかを明示します。「ランダムDB failure」では、検査したstate transitionが分かりません。

oracleには最終row、operation record、outbox、commit/rollback順序、connection処分を含めます。mockの`commit called = true`だけでは、公開された変更を証明できません。

cancelとの競合も順序を制御して置きます。commit前のcancelならrollback、commit後のcancelならcommit済みresultの回収など、境界ごとのcontractを確認します。目的はerror pathを通すことではなく、どのfailure pointでもdomain invariantとoutcome分類を保つことです。

### リポジトリの通信例で照合する

`tests/examples/practical/std_net/README.md` から、HTTP、UDP、TCPのループバック例を開けます。HTTPの例ではURLからパスとクエリを取り出して送り、フラグメントはクライアント側に留まります。レスポンスの成功を確認した後で、ヘッダーの形式違反や応答の途中終了を試してください。UDPとTCPは、通信前の準備、呼び出し、終了処理を順に追います。使用するエンドポイント、相手側の準備、許可するCapabilityは例ごとに確認します。

## 14. 継続Project: Remote Session Collector

ここまでの外部境界、retry、idempotency、transaction、failure testを一つの継続projectへ統合します。題材はremote sessionからeventを収集し、検証して保存するcollectorです。

完成条件はhappy pathの通信だけではありません。clientとserverのstage、bounded queue、error mapping、shutdown、観測可能性を一つのlifecycleとして設計します。各節では「どこまで受理したか」「再試行できるか」「停止後に何が残るか」を証拠にします。

### 14.1 Requirement

V10のbounded pipelineが生成したreportをremote collectorへ送ります。機能要件は「reportをPOSTする」だけでは不十分です。入力受付、転送、保存、応答の各境界で、識別子、容量、時間、再送の契約を固定します。

report envelopeは次のfieldを持ちます。

- `version`: envelope自体の形式
- `operation_id`: retryを同一操作へ束ねるID
- `source_id`: 送信元の安定した識別子
- `created_at`: report生成時刻
- `schema_version`: payloadの解釈規則
- `payload`: 収集対象のreport
- `checksum`: canonical bytesに対する完全性検査

`version`と`schema_version`は兼用しません。外包みだけが変わる場合と、payloadの意味が変わる場合を別々に進化させるためです。checksum対象のcanonicalizationもversion contractに含めます。

resource requirementはbody上限1 MiB、同時upload 4、待機queue 16、全体deadline 30秒です。queueが満杯のときは無制限に待たず、受付前なら`OverCapacity`として拒否します。受付後に失敗した操作と混同しないため、enqueue成立をacceptance pointとして記録します。

clientは`net.http.client` capabilityを要求し、destinationをHTTPS URLのallowlistと照合します。文字列prefixではなく、parse済みのscheme、host、portを検査します。redirect先にも同じpolicyを再適用し、allowlist外へauthorityを運びません。

成功条件は、collectorが`operation_id`を保存し、同じIDの再送に対して同じ結果を返せることです。HTTP 2xxだけで保存を推測しません。response lossではresult unknownとし、照会または同一IDの安全な再送で確定します。

current Remlについては、TLSとpublic runnerの実動をこの章だけで保証しません。設計contract、current check-only source、pure policyの実行証拠、既存fixed loopback laneを区別します。教材が証明する範囲を明記することもrequirementの一部です。

### 14.2 Client stages

client pipelineは一つの`send`へ畳まず、再開可能なstageとして設計します。

1. domain reportをschemaと上限に照らして検証する
2. version規則に従うcanonical encodingからchecksumを作る
3. operation IDとenvelopeを永続outboxへ保存する
4. bounded senderがqueueから取り出し、requestを構築する
5. 共通deadline内でconnect、write、readを進める
6. responseをtransport、status、decode、domainの順に分類する
7. commit receiptをoutboxへ保存し、`sent`へ遷移する

stage 3がclient側のacceptance pointです。domain側の処理とoutbox insertを別commitにすると、reportだけが生成されて送信記録が残らない期間が生じます。同じstorage transactionに置けない構成では、両者を結ぶreconciliation keyと補償scanが必要です。

senderはoutbox rowをclaimしますが、同時upload数は4件を超えません。claimにはownerとlease期限を持たせ、worker crash後に再取得できるようにします。lease切れはoperationの失敗ではなくownershipの失効です。別workerが同じoperation IDを再送してもserver側で重複effectを作りません。

response decoderは早い層の失敗へ後段の意味を付けません。接続失敗をdomain rejectionにせず、malformed bodyを`NotAuthorized`にしません。retry policyへ渡すのは分類済みerror、attempt番号、残りdeadline、server hintです。

process crashがsend後・receipt保存前に起きると、serverは保存済みでもclientは未確定です。次のstartupでは、同じoperation IDと同じfingerprintで再送します。server idempotency recordが同じreceiptを返したら、clientは新しい成功と数えず、未完了操作を確定します。

outbox rowの削除はreceipt commit後に行います。監査や照会が必要なら即時削除せず、`sent_at`とreceiptを保持してretention policyで掃除します。oracleはrequest回数だけでなく、outbox state、operation ID、receipt、attempt sequence、startup後の再開結果も含みます。

### 14.3 Server stages

serverはコストの高い処理へ進む前に、コストの低い検査から順にrequestを絞り込みます。

1. wire上のbody sizeを上限と照合する
2. content typeとenvelope versionを検査する
3. authenticationでcaller identityを得る
4. schemaとfield limitを検査する
5. canonical bytesからchecksumを再計算する
6. caller、source、operationに対するauthorizationを判定する
7. idempotency recordを検索または作成する
8. session dataを保存し、receiptを確定する

圧縮入力では展開後の上限も別に持ちます。checksumは偶発的破損を検出するためのものであり、authenticationの代わりにはなりません。

idempotency lookupはkeyだけでなくrequest fingerprintも比較します。同じkey・同じfingerprintが`completed`なら保存済みresponseをreplayします。`in-progress`なら処理を重ねず、照会先または再試行時刻を含むstatusを返します。同じkeyで異なるfingerprintなら`IdempotencyConflict`です。

new operationではsingle ownerを確立してからbusiness writeへ進みます。idempotency recordとsession dataを一つのtransactionでcommitし、recordにはstatus、fingerprint、receipt、committed_atを保存します。片方だけcommitすると重複effectか永続的なin-progressが生まれます。

commit後にresponse encodingやconnection writeが失敗しても、rollback済みとは扱いません。clientの再送にはcompleted recordから同じreceiptを再構成します。

error responseも層を保ち、schema拒否、authority拒否、conflict、storage unavailableを分けます。内部driver errorやsecretは露出しません。

auditにはoperation ID、source ID、schema version、bytes、outcome、elapsed、trace IDを残し、payloadやcredentialは残しません。oracleはstatus codeだけでなく、idempotency record、session row、receipt、auditの対応関係も含みます。

### 14.4 Backpressure

backpressureはserverの429だけではなく、producerからstorageまでの全bufferを有限にする契約です。各境界でcapacity、満杯時の動作、待機上限を決めます。

client queueが16件で満杯なら、local producerへ`Paused`または`Rejected`を返します。非同期に受け取って裏で無制限に積みません。受付済みならoutboxへ永続化し、未受付ならoperation IDを処理中として残さないようにします。

network sender taskをreport数だけspawnせず、同時upload 4のworkerがqueueから需要を出します。retryも同じcapacityを消費しますが、retryだけでslotを占有しないようfresh/retry laneへquotaを割り当てます。古い失敗操作を無限に優先して新規uploadを飢餓にしません。

serverはactive request、展開中bytes、storage writeのadmission limitを持ちます。超過時は契約に応じて429または503を返し、利用可能なら`Retry-After`を付けます。clientはhintをdeadlineとretry budgetへ照合し、deadline後まで待つhintには従いません。

body streaming中にdownstream storageが遅ければread demandを止めます。ただしproxy、HTTP library、runtimeが全bodyを先にbufferするなら、applicationのstreamingだけではmemoryの上限として機能しません。各層のbuffer sizeと拒否位置をcapacity inventoryへ記録します。

遅いclientがconnectionとparser stateを保持し続ける場合にも、header/body idle timeoutと最小progress条件を置きます。切断時は部分file、temporary row、permitを解放します。

testではqueue 16件の境界、worker 4件の上限、retryとfreshの公平性、storage停止時のread抑制をcontrolled schedulerで確認します。oracleは「429を返した」だけでなく、最大resident bytes、active task数、queue depth、permit解放、受付済みoperationの欠落がないことも含みます。

### 14.5 Error mapping

error mappingは、低層errorの名前を変える処理ではありません。次のactionを決めるpublic classificationです。clientは`Reject`、`Retry`、`RefreshThenRetry`、`QueryOutcome`、`DeadLetter`へ分けます。

local encode/schema errorは同じ入力で再試行しても直らないため`Reject`です。capability deniedとURL policy violationもconfig/security failureとして停止します。権限拒否を一時的network failureへ写すと、許可されないdestinationへ繰り返し接続します。

connect refused、名前解決の一時失敗、503は、分類が一時的でretry budgetが残る場合だけ`Retry`です。serverの`Retry-After`はhintであり、残りdeadline、attempt上限、local capacityより優先されません。429と503も常にretry可能とは限らず、response contractを検査します。

request body送信後のtimeoutやconnection lossでは、serverがcommit済みかどうか分かりません。`QueryOutcome`とし、operation IDで照会するか、同じidempotency key・fingerprintで再送します。新しいkeyを発行すると重複effectを防げません。

401/403は自動retryしません。期限切れcredentialを一度だけ更新できるpolicyが明示されている場合に限り`RefreshThenRetry`へ進みます。更新後も拒否されたら停止します。credential refresh loopを通常retry budgetの外へ隠しません。

serverの409 key conflictは、key再利用またはcanonicalization driftを示すprogrammer/protocol errorです。keyを変えて通過させず、operation ID、期待fingerprint、実fingerprintをpayloadなしで診断へ残します。

422 schema/domain errorは修正なしに成功しません。安全なdiagnosticとmetadataを`DeadLetter`へ送り、運用者が修正・破棄・明示再投入を選べるようにします。secretやpayload全体は複製しません。

2xxでもreceipt decodeやfield validationに失敗すればprotocol violationです。server successを推測せず`QueryOutcome`へ進みます。mapping testはstatus codeだけでなく、送信phase、bytes sent、idempotency availability、budget、credential stateをtable inputにし、選ばれたactionをoracleにします。

### 14.6 Shutdown

shutdownはprocessを即座に止めるsignalではなく、受付済みoperationを安全に手放すprotocolです。

1. lifecycleを`Draining`へ遷移し、新規report受付を止める
2. 進行中のoutbox transactionをcommitまたはrollbackまで完了する
3. queueから新しいsendを開始せず、in-flight requestだけをgrace period内で待つ
4. 期限後に残るrequestへcancelを伝播する
5. response reader、body stream、connection、permitをjoinして解放する
6. checkpointとshutdown summaryを保存して終了する

`Draining`中のrequestには未受付と分かる結果を返します。acceptance pointを越えたreportはoutboxに残り、次のstartupで再開します。

grace periodはrequestのdeadlineを延長しません。requestのdeadlineとgrace periodのうち短い方を使います。cancel後もtaskをdetachせずjoinし、疑わしいconnectionはpoolへ戻しません。

receipt未commitのoperationは成功と推測して削除せず、unconfirmedとしてoutboxへ残します。

logger、audit、storageはsenderより先に止めません。最後のcancel、receipt、cleanup failureを記録できなくなるためです。依存関係の逆順に閉じ、各closeにも短いdeadlineを設けます。

testでは受付停止との競合、grace内完了、grace超過を順序制御します。oracleは残存outbox、active taskゼロ、permit返却、connection処分です。

### 14.7 Observability

観測可能性はlogを増やすことではなく、operationの現在地と結果を安全に照会できることです。

metricsは少なくとも次を持ちます。

- queue depth、active worker、in-flight request
- accepted、sent、retry、unknown、rejected、dead-letterの件数
- request/response body bytes
- queue wait、attempt、end-to-end latency

queue depthはgauge、latencyは分布として記録します。outcome、stage、protocol versionのような有限集合はlabelにできます。一方、operation ID、source ID、URL、error messageはcardinalityが無制限になるためlabelにしません。

traceではclientのlogical operationを親にし、各attemptを子spanにします。serverはvalidation、idempotency lookup、commitをspanへ分けます。operation IDはretry間で同じですが、attempt IDは毎回変えます。

structured logにはstage、outcome、attempt、残りdeadline、status、bytes、elapsedを残します。secret header、URL credential、payload、raw database errorはredactします。query stringも安全とはみなしません。

metricsやtraceの欠落でbusiness commitを失敗させません。durable auditが必須ならtransactionとのatomicityを明記し、best effort telemetryと混同しません。

dashboardではunknownの滞留、dead-letter増加、queue飽和、retry amplificationを監視します。operation IDからdurable recordをたどり、payloadを見ずに受付、attempt、commit、receiptの時系列を復元できることが完成条件です。

## 15. Security

network programでは、正しいbytesを交換できることと、安全な相手・入力・保存先だけを扱うことは別の性質です。外部入力はdestination、transport、credential、decoder、storageの各境界でauthorityとresourceを消費します。

この章ではSSRF、TLS、secret、deserialization、replay、database safetyを独立した防御層として確認します。一つの検査へ安全性を集約せず、拒否理由と監査証拠を境界ごとに残します。

### 15.1 SSRF

SSRFは、applicationのnetwork authorityを攻撃者指定のdestinationへ代理行使させる問題です。untrusted URLからinternal metadata service、localhost、private network、管理portへ接続させません。

prefix検査では不十分です。URLをparseし、scheme、userinfo、host、portを検査します。通常はHTTPSへ絞り、userinfo、曖昧なhost、想定外のportを拒否します。

host allowlistを通過しても、DNS解決後のaddressを検査します。loopback、link-local、private、multicast、unspecifiedをIPv4/IPv6で分類します。IPv4-mapped IPv6、数値表記、末尾dotも逃げ道にしません。

validation後に再解決してconnectするとDNS rebindingの余地が生まれます。検査したaddress集合と実際のconnect先を結び付けます。pool再利用時もauthorityとpeerを確認します。

redirectは新しいrequestです。各hopでscheme、host、port、addressを再検査し、hop数を制限します。許可hostからprivate addressへredirectされても従いません。

failureはURL policy violationとして確定拒否し、network retryへ送りません。

testではlocalhost、metadata address、private IPv4、mapped IPv6、DNS answer変化、redirect chainを固定fixtureで検査します。oracleは「validatorが呼ばれた」ではなく、検査済みpeer以外へconnectが発生しないことです。

### 15.2 TLS boundary

TLSは通信路のconfidentiality、integrity、peer authenticationを提供します。ただし、business operationのauthorizationやpayload schema、idempotencyはTLSの外側に残ります。

client側では少なくとも次をdeployment profileへ固定します。

- certificate chainと有効期間の検証
- 接続先hostnameとcertificate identityの照合
- trust storeの供給元と更新方法
- 許可するTLS versionと暗号suite
- revocationを扱う場合のfailure policy
- client certificateを使う範囲とidentity mapping

certificate validationを無効化したHTTPSはattackerをpeerとして受け入れます。開発用skip-verifyをproductionへ持ち込まず、effective policyを起動時に検査します。

server側はcertificate/private keyの読み込み、更新、期限監視を運用契約に含めます。mTLSではcertificate subjectをapplication roleへ直結せず、明示的なidentity mappingを通します。

TLS terminationがproxyにある場合、applicationまでの内部hopを別のtrust boundaryにします。forwarded headerは信頼済みproxyから来た場合だけ採用します。

handshake failure、hostname mismatch、expired certificateは安全側へ失敗させます。retry前に一時失敗か、設定・security failureかを分類します。

current fixed HTTP loopbackはplain local transportであり、TLS証拠ではありません。保証にはtarget別trust store、certificate fixture、negative handshake testの別laneが必要です。設計contractと現在の証拠範囲を混同しません。

### 15.3 Secret handling

secret handlingは「passwordというfieldを隠す」だけでは足りません。Authorization、cookie、API key、database credential、client key、署名材料を、取得から破棄まで機密値として扱います。

secretは設定fileへ直書きせず、必要なprocessへだけ渡し、利用範囲とlifetimeを狭めます。rotationではold/new credentialの共存期間と切り替えを決めます。

log、audit、trace、metric label、error bodyへsecretを出しません。headerの記録にはallowlistを使います。unknown headerのdumpは将来追加されたcredentialを漏らします。値のhashも用途がなければ残しません。

URLのuserinfoとqueryにもsecretがあり得ます。diagnostic用URLはparse後にuserinfoとqueryを除去します。pathはroute templateだけを記録し、parse失敗時にraw inputへfallbackしません。

libraryやdriverのerror textを外部responseやlogへ入れず、public categoryと安全なmetadataへ写します。panic、test snapshot、CI artifactも同じinventoryに含めます。

secretのdebug表示をredactedにし、明示的なexpose操作を狭いadapterへ閉じ込めます。

negative testではheader、URL、driver errorへ識別用canary secretを入れ、生成されたlog、trace、report、artifactを検索します。正常応答だけでなくfailure pathとshutdown時にも0件であることをoracleにします。

### 15.4 Deserialization safety

deserializationはbytesを値へ変換するだけでなく、attackerの入力からmemoryやCPUを消費し、型やobject graphを構築する境界です。parserが受理できることと、applicationが安全に扱えることを分けます。

decode前後に複数のlimitを置きます。

- wire bytesと展開後bytes
- nest depthとcontainer総数
- array要素数、map entry数、string長
- numberの桁数、範囲、変換先型
- field数とunknown field数
- parse/validation全体のdeadline

compressed bytesが小さくても展開後は巨大になり得ます。streaming decompressorへexpanded byte budgetを渡し、超過時はdecoderへ届く前に停止します。部分的に作ったbufferやtemporary fileも解放します。

duplicate keyの扱いをparserの既定に任せません。first wins、last wins、errorのどれかをschema contractに固定します。署名検証側とbusiness decoder側で扱いが違うと、検証した値と実際に使う値が食い違います。security境界では原則としてduplicateを拒否します。

numberは一度無制限の値として受けて後から狭めず、桁数とtarget rangeを早期に検査します。overflow、非有限値、負のsizeを拒否します。textはencodingを先に確定し、invalid Unicodeや不正なescapeをreplacementで黙って通しません。

polymorphic type名やclass名を入力から解決して任意のcodeをloadしません。schemaには許可するkindと対応するconstructorを閉じた集合として列挙します。unknown kindはdynamic extensionへ流さず、version/schema errorとして拒否します。

testではdepth、length、expanded bytesを上限の直前・一致・超過で検査します。duplicate key、overflow、invalid Unicode、unknown kindもnegative corpusへ固定し、拒否category、resource解放、処理時間上限をoracleにします。

### 15.5 Replay

idempotencyとreplay protectionは目的が違います。idempotency keyは同じbusiness operationの重複effectを抑えますが、盗まれた正当なrequestを攻撃者が再送するauthorityまでは失効させません。

署名対象にはmethod、canonical path、選定header、body hash、caller identity、timestamp、nonceを含めます。canonicalizationをprotocol versionへ固定し、署名済みfieldを後段で書き換えません。

serverはtimestampを許容windowと照合し、caller scopeでnonceを一度だけ受理します。windowは時刻同期と最大配送遅延から決めます。

nonce storeにはcapacity、expiry、partition keyを持たせ、署名windowが閉じるまで保持します。capacity超過時に検査をbypassせず、fail closedまたは明示的なdegraded policyを選びます。

nonceを先に消費すると後段のfailure時にもretryを拒否してしまい、commit後まで記録しなければ同時replayの余地が生じます。nonce reservationとbusiness outcomeを1つのtransactionに置くか、`reserved/completed` stateを持たせます。

response loss後の同一operation再送は、許可されたretryとして新しいtimestamp/nonceと同じidempotency keyを使います。request bytes全体をそのままreplayする方式と混同しません。

testではwindow直前・境界・超過、nonce同時使用、store満杯、clock skew、commit後response lossを制御します。oracleはsignature validationだけでなく、nonce state、business effect数、idempotency result、拒否categoryです。

### 15.6 Database safety

database safetyはquery injectionだけでなく、credential、migration、backup、監査を含むstorage boundaryの契約です。

query parameterは文字列連結せずparameter bindingを使います。table名やsort directionのような構造要素は閉じたallowlistから選び、値とquery structureを分けます。

credentialはservice/environmentごとに分け、最小権限に絞ります。通常のrequest用roleには、schema変更、backup、user管理の権限を与えません。

migration artifactはdigestで識別し、review済みplanと実行直前のartifactを一致させます。driftがある場合は停止します。approvalはtarget、digest、期限に結び付けます。

backupは保存・転送時にencryptし、key accessを分離します。accessとretentionを監査します。backup成功はrestore可能性を証明しないため、隔離環境でrestore drillを行います。

rollbackも高権限operationです。通常のapplication capabilityから分け、対象migration、schema fingerprint、approvalを要求します。障害対応でも検査を迂回しません。

logにはquery template ID、duration、rows、outcome、transaction IDを残せますが、bound secretや個人dataは残しません。testではinjection payload、allowlist外identifier、least-privilege拒否、artifact drift、unauthorized restore/rollbackをnegative caseにします。

## 16. PerformanceとCapacity

性能は平均latencyを短くすることだけではありません。外部境界では、deadline内にどれだけのoperationを受け入れ、負荷がcapacityを超えたときにどの品質を保つかを測ります。

この章ではlatency budget、connection reuse、batching、compressionを扱います。最適化前後でcorrectness、resource上限、failure classificationを変えず、改善と引き換えに増える待ち時間・memory・複雑性も測定対象にします。

### 16.1 Latency budget

end-to-end deadlineだけでは、どのstageで時間を使ったかが分かりません。DNS、pool wait、connect、TLS、request write、server queue、processing、response readへ分解します。

budgetはtimeoutの足し算ではありません。開始時にabsolute deadlineを作り、各stageは残り時間で動きます。retryごとに新しいtimeoutを与えると全体deadlineを超えます。

stage上限と共有slackを持たせられます。DNSで余った時間をreadへ回せても、connectが全slackを使い切らないように上限を維持します。pool waitも無視しません。

測定値はp50/p95/p99を持ちます。平均が安定してもtail latencyがdeadlineを超えればtimeoutになります。sample数、負荷、payload size、reuse率、warm/cold条件も記録します。

timeoutにはphaseと残りbudgetを付けます。`Timeout`だけではDNS、pool starvation、server processing、response stallを区別できません。attempt traceとserver timingが対応する場合も、clock差を含むためclient観測とserver観測を別に保持します。

queueingは負荷に対して非線形に増えます。単体requestの処理時間だけを改善しても、capacity付近のqueue waitが支配的ならp99は下がりません。concurrencyを増やす前にqueue depth、utilization、downstream saturationを測ります。

testではfake clockとcontrolled delayで各phaseをdeadline直前・一致・超過へ置きます。oracleは終了時刻だけでなくtimeout phase、cancel伝播、resource解放、attempt停止です。benchmarkでは同じscenarioと環境metadataを保存し、改善を再現可能にします。

### 16.2 Connection reuse

connection reuseはDNS、TCP、TLS handshakeのcostを償却します。一方、poolはmemoryとserver slotを保持するため、大きければ速いとは限りません。

pool keyにはscheme、host、port、proxy、TLS profileなど共有可能なauthorityを含めます。hostが同じでも、trust contextの異なるconnectionは共有しません。

capacityはglobal/destination別上限を持ち、遅いdestinationが全connectionを占有しないようにします。replica数を掛けた総connection数をserver limitと比較します。

idle timeout、max lifetime、max requestsでstale connectionを残しません。最初のI/Oでstaleならbudget内で切り替えますが、write後のfailureはblind retryしません。

bodyを最後まで読み、framingが確定し、errorがない場合だけpoolへ戻します。cancel、partial response、malformed frame、timeout後はdiscardし、cleanup前にslotを返しません。

pool waitもdeadline/cancelに従います。cancel済みwaiterへ後からconnectionを渡さず、permit ownershipを一箇所にします。

benchmarkではcold/warmを分け、reuse率、handshake数、pool wait、active/idle数、discard理由を記録します。failure testではstale peer、partial body、cancel競合、destination飢餓を置き、connection上限と再利用判定をoracleにします。

### 16.3 Batching

small messageのbatchは固定costを減らします。一方、最初のitemのlatencyが増え、failureはbatch全体と要素単位の二層になります。

flush条件は最大item数、encoded bytes、最大待ち時間です。どれかに達したら送ります。shutdown時にも、残っているbatchをflushするか、outboxへ戻します。

envelopeにはbatch ID、各要素には安定したelement IDとfingerprintを持たせます。responseは要素ごとのaccepted、rejected、retryable、unknownとreceiptを返し、element IDで対応付けます。

partial failureでは成功receiptをoutboxへcommitし、対象だけを同じelement IDで再送します。serverも要素単位のidempotency recordを持ち、batch transport再送と重複防止を分けます。

atomic batchならtransaction上限とfailure contractを明記します。大きなbatchはlock時間とrollback costを増やし、一件の不正入力が全体を止めます。

batch builder自体もbounded queueです。tenant/source別にfairnessを持たせ、一つの高traffic sourceだけでbatchとworkerを占有しないようにします。deadlineが近いitemは次の大batchを待たず早期flushします。

benchmarkではbatch sizeに対するthroughput、first-item latency、bytes/message、server transaction時間を測ります。testではsize/bytes/time境界、partial result、response loss、shutdown flushを制御し、各elementが最終的に一つのoutcomeへ確定することをoracleにします。

### 16.4 Compression

compressionは転送bytesを減らす代わりにCPU、memory、latencyを使います。固定costがあるため、small bodyではかえってサイズが大きくなり、処理も遅くなる場合があります。

適用policyはcontent type、size threshold、期待圧縮率、CPU budget、deadlineで決めます。圧縮済み画像を再圧縮せず、text/JSONなどを候補にします。

送信側がcodec/versionを示し、受信側は許可listから選びます。未知のencodingはloadしません。多段encodingは段数と順序を制限し、checksum対象も固定します。

decompressorにはexpanded byte/ratio limitとCPU/deadline budgetを渡し、streaming中も超過時点で停止します。partial bufferもcleanupします。

圧縮率だけを成功指標にしません。送信CPU、受信CPU、end-to-end latency、wire bytes、peak memoryを同じscenarioで測ります。threshold前後とpayload distributionも含め、平均的なbodyだけでpolicyを決めません。

secretを含むpayloadと攻撃者が制御するtextを同じcompression contextへ入れると、size差がside channelになる場合があります。機密値を混ぜない、contextを共有しない、必要ならcompressionを無効化するというsecurity policyを先に選びます。

testではthreshold直前・一致・超過、低圧縮/高圧縮payload、未知codec、巨大expanded data、deadline超過を置きます。oracleはencoding選択、decoded equality、resource上限、cleanup、error categoryです。

## 17. Evidenceを読む

外部境界の機能は、sourceが存在すること、検査に通ること、実際にoperationが完了することを別の証拠として読みます。狭い成功を巻全体の保証へ一般化しません。

この章ではpublic probe、fixed net pipeline、schema/migration lane、negative evidenceを比較します。それぞれが証明する対象、実行環境、oracle、証明しない範囲を揃え、current implementationについて安全に述べられる結論を組み立てます。

### 17.1 Public probe

public probeは読者が使うcommand/engineでbook fixtureを検査します。同じsourceをpublic check、test、runへ順に渡し、到達したvalidation levelを記録します。

check passはsyntax、名前、型、effect/capability宣言の受理を示します。test passはharnessとreport生成を示しますが、operation実行や外部stateは証明しません。

V11 baseline probeでは、URL、JSON、schema/migration surfaceのMIR runは未解決操作で、HTTP/socket surfaceは型契約不足で止まりました。その後のoperation単位の改修で、URL・JSON・空field schema/migration plannerは公開MIRで完遂するようになりました。HTTP client/requestとTCP/UDP host操作はdirect fixtureでfrontendを通過し、現在は`execution.mir.operation_unsupported`として対象operation IDを保持します。

recordにはsource digest、command、engine/target、exit、diagnostic、出力、実行日時を残します。失敗後の挙動を推測せず、check-only labelを本文・inventory・例で揃えます。

将来gapが解消されたら、別の簡単なsourceへ置き換えず同じfixtureを再実行します。run exit 0だけで昇格せず、実値output、最終state、failure case、resource cleanupのoracleを追加します。URL parseなら構造とroundtrip、HTTPならrequest/responseとredirect、socketならpeer dataとclose状態を対象にします。

一件のsuccessでAPI群全体をrunnableにしません。componentとoperationごとにinventoryを更新し、未検証targetやTLSなどは非保証として残します。public probeの価値は緑色の数ではなく、読者sourceから実行結果までの最初の切断点を再現可能に示すことです。

### 17.2 Fixed net pipeline

fixed net pipelineは、選定したnetwork scenarioをcompilerからnative processまで通すowner evidenceです。Gate47はHTTP、UDP、TCPで同じacceptance ladderを使います。

ladderはfrontend diagnosticsなし、MIR、LLVM/object、link、binary、application exit 0です。peerが必要ならhelper、期待payload、helper exit 0も含めます。途中artifactやapplicationだけのexit 0では合格にしません。

HTTPはfixed GET/POST、TCPはconnect/listen/accept/close、UDPはsend/receive/closeを選定します。loopback、port、capability、target、helper順序もcontractです。stdoutは期待するaudit行または0 byteに固定します。

このlaneはnative lowering、runtime bridge、OS call、cleanupの選定経路が接続されている強い証拠です。ただし、host I/Oの公開MIR成功を示すものではなく、engine別availabilityの`narrow`と`unsupported`を上書きしません。

loopback成功はarbitrary host、DNS、proxy、TLS、internet、全socket optionを保証しません。HTTP GET/POSTもmulti-value headerやredirectを証明せず、別targetのengine parityも別証拠です。

failureはmalformed header、bind/connect error、timeout、partial data、cleanupを個別owner testで固定します。recordにはdigest、toolchain、target、command、helper、exit、出力、生成物を残し、古いbinaryを成功と数えません。

### 17.3 Schema/migration lane

schema/migration laneは「DB機能pass」ではなく、build、diff、patch、plan、verify、backup、rollbackを狭いownerへ分けた証拠です。

buildは選定したfieldからartifactを作る証拠です。diffは変更集合、patchは適用、planは順序・risk・approvalを扱う別operationです。build passからdiffの完全性やplan qualityを推測しません。

input digest、operation、output artifact、oracleを対応付けます。diffは期待集合、patchは適用後equality、planはstep順序とfingerprintを検査し、exit 0だけをoracleにしません。

verify ownerは`Schema<string>`のequality/mismatch、backup/rollbackは`string` の往復とinvalid pathに限定されます。`experimental_migration`付きstaticlibもcontractです。arbitrary row type、production transaction、large datasetは保証しません。

generic signatureがあっても、runtimeでの任意型は保証しません。owner testが具体化した型、engine、feature、artifactをscopeとし、`Schema<T>`をgeneric全面実装へ読み替えません。

String backupはproductionのencryption、retention、access control、point-in-time consistencyとは別です。rollbackもdestructive schema reversal全体へ一般化しません。

昇格時は具体型とscenarioを一件ずつ追加し、old evidenceを置換せずscopeを広げます。failureとしてmismatch、artifact drift、invalid path、featureなし、restore corruptionを個別に固定し、どこまで再開できるかをoracleにします。

### 17.4 Negative evidence

negative evidenceは「未実装」と片付ける記録ではありません。到達境界と次のownerを限定する証拠です。

`execution.mir.operation_unsupported`は、check後にpublic engineがcanonical operation IDを認識したうえで実装なしと判定した境界です。APIや型が無効とは限らないため、engine availabilityとruntime ownerを調べます。別APIへの書き換えはgapを隠します。

旧baselineで観測した`type contract missing`は、record representationを実行層へ渡す契約不足を示していました。peer拒否やtimeoutではなく、loweringで失われた型情報を調べる診断です。現行direct fixtureはこの境界を越え、operation単位のunsupportedへ到達します。

fixed passは選定native route、public failureは読者sourceからpublic engineへのrouteです。片方で他方を上書きせず、並べて接続済み範囲とgapを特定します。

negative recordには日付、source digest、command、engine/target、feature、exit、primary diagnostic、stage、stdout/stderrを残します。期待failureならdiagnostic codeと位置もoracleにし、「非0ならpass」にはしません。toolchain更新後の再現可否も別runとして追記します。

failureから言えることにも上限があります。一つの`execution.mir.operation_unsupported`で同moduleの全operationが未接続とは断定せず、旧type contract failureを言語全体のrecord semantics欠陥へ広げません。component、operation、engine、targetを主語にします。

gap解消後もnegative evidenceを削除しません。旧診断、修正owner、新しい実値oracle、failure/resource testを昇格履歴として結びます。これにより「いつから何がrunnableになったか」と、まだ保証しない範囲を読者が追跡できます。

## 18. Edition change

edition changeではAPI追加だけでBook labelを変えません。読者のpublic routeでgap、observable oracle、failure/resource contractを再検証します。

| Surface | public check | public MIR run | selected evidence | Book label |
| --- | --- | --- | --- | --- |
| pure wire/retry/tx model | pass | pass | book validator | runnable |
| URL | pass | pass | MIR/native roundtrip | runnable |
| HTTP | pass | operation unsupported | GET/POST/failure loopback pass | check-only |
| TCP/UDP | pass | operation unsupported | lifecycle・TCP data-plane loopback pass | check-only |
| JSON | pass | pass | MIR/native deterministic stringify | runnable |
| schema | pass | pass（空field slice） | build/diff/patch/plan lanes | runnable-narrow |
| migration | pass | pass（planner slice） | narrow experimental runtime lanes | runnable-narrow |

check passはsource contract、MIR runはpublic engine到達性、selected evidenceは限定ownerの実動です。三列を互いに代用しません。

pure wire/retry/transaction modelは同じbook sourceと期待値oracleがpublic MIRで通るため`runnable`です。ただしnetwork I/Oではなくpolicy/state transitionの範囲です。

HTTPとhost socketはcheck passでもpublic MIRがoperation単位でunsupportedのため、fixed owner passがあっても`check-only`です。URL・JSON・schema/migrationは、availability正本で`supported`となった具体的operationだけを昇格させます。

### 昇格の共通条件

昇格candidateは次を一組で提出します。

1. 既存と同じpublic sourceまたは意味を保った明示diff
2. toolchain、engine、target、featureとdigest
3. public runのexitとobservable output/state oracle
4. 代表的なfailure caseとprimary diagnostic
5. capability、deadline、resource cleanupの条件
6. 旧negative evidenceから新証拠への追跡link

exit 0や内部testだけでは昇格しません。簡単な代替sourceも旧gapを解消しません。既存行を残し、検証日と証拠refを更新します。

### Surface別の追加oracle

URLはparse/build/to_textの構造、failure、roundtripを確認します。

HTTPはbody、header limit、malformed response、redirect、timeout outcome、cleanupを分け、GET成功をTLSやinternetへ広げません。

TCP/UDPはpartial I/O、close、timeout/cancel、resource上限を確認します。loopbackからdelivery保証や全optionへ広げません。

JSONはroundtrip、duplicate key、number、Unicode、depth limitを、schemaはbuild/diff/patch/planを別oracleにします。

migrationはfeatureなしrouteへ昇格するか、feature workflowを公開します。具体型、artifact、restore/failureを記録し、String ownerからproductionへ飛躍しません。

### 降格と再開

既存runnableがcheck/run失敗、oracle drift、resource leakを起こしたらoperationをreopenし、scopeを記録してcheck-onlyへ戻します。edition changeは読者が再現できるcurrent truthの更新です。

## 19. Checklist

このchecklistは「考慮済み」の確認ではなく、contractとevidenceを閉じるために使います。各項目へowner、artifact、positive/negative oracle、再開条件を添えます。

### Protocol

- [ ] envelope version、kind、size、ordering、terminal conditionがある。
- [ ] bytes/frame/message/domainを分けた。
- [ ] duplicate、reorder、partial、EOFを定義した。
- [ ] compatibility matrixとgolden fixtureがある。

未知version/kindの拒否層を確認します。sizeはwire、expanded、messageを分け、ordering/terminal conditionをduplicate、gap、途中EOFにも適用します。

canonical bytes、roundtrip、fragmentation、malformed input、old/new matrixを検査し、再encodeのequalityまたは許容差を明記します。

### Network

- [ ] capability、destination、redirect policyがある。
- [ ] deadlineを全stageへ伝播する。
- [ ] partial read/write loopとbody limitがある。
- [ ] timeout後のinner termination/pool policyがある。
- [ ] helper/application双方のexitを検査する。

destinationはscheme、host、port、resolved peerまで確認し、redirectごとに再検査します。deadlineはstageごとに更新せず、残り時間を伝播します。

partial I/O、body上限、cancel、疑わしいconnectionのdiscardを検査します。loopbackはpayload、helper/application exit、cleanupを一組のoracleにします。

### RetryとIdempotency

- [ ] retryable categoryとresult unknownを分けた。
- [ ] attempts、time、global budget、backoff/jitterがある。
- [ ] idempotency keyとpayload fingerprintをatomicに保存する。
- [ ] in-progress duplicate、expiry、key conflictを定義した。

retry decisionはerror、phase、idempotency、残りdeadline/budgetを入力にするpure policyで検査し、timeout更新やretry stormを許しません。

同一fingerprintのcompleted/in-progressと異なるfingerprintのconflictを分けます。response loss、競合、expiry、crash再送において、effectが一回のみであることをstorageから確認します。

### Transaction

- [ ] domain use caseとadapter transactionを分離した。
- [ ] commit point、commit unknown、rollback failureを扱う。
- [ ] external effectをtransaction内へ混ぜていない。
- [ ] migration plan、backup、verify、rollbackを分けた。

ownerはbegin/commit/rollbackとconnectionを一箇所にまとめます。commit response lossはrecordで照会し、rollback failureで不確定ならin-doubtにします。

external effectはoutboxへ出します。migrationはbuild/diff/patch/plan、backup/restore、verifyを別oracleにし、fingerprint driftで停止します。

### SecurityとOperation

- [ ] SSRF、TLS、secret、replay、decode limitをreviewした。
- [ ] queue/body/connection/retryのcapacityがある。
- [ ] metric labelへoperation ID/secretを入れていない。
- [ ] shutdown後のunconfirmed operationを永続化する。

SSRF対策ではvalidationと接続先peerを結び付け、TLSとauthorizationを分けます。secretはartifactまで対象にcanary検索し、decoderとnonce storeにcapacity/expiryを設けます。

capacityはproducerからstorageまでinventoryを作成し、pause/rejectとfairnessを決めます。metricsには有限labelを使い、shutdown時はdrain/cancel/join後にunconfirmed operationを残します。

### Exit condition

全checkboxが埋まってもartifactとfailure再現がなければ未完了です。public probe、fixed owner、negative fixtureを分け、labelと非保証をedition tableへ反映します。未解決項目にはowner、command、再開条件を残します。

## 20. 演習

この章では、外部境界の設計をartifactとoracleへ変換します。各演習でhappy pathだけを作らず、入力境界、結果不明、resource上限、再開条件を少なくとも一つ扱ってください。

提出物には前提、contract、状態または時間線、positive/negative case、証拠levelを含めます。current Remlでcheck-onlyのsurfaceについては実行結果を創作せず、pure model、manual trace、fixed ownerのどれで検証したかを明記します。

### 演習1: Protocol envelope

version、kind、operation ID、payload、checksumを持つenvelopeを設計します。bytesからdomain valueまでの処理を次のstageに分けてください。

1. encoding/frame decode
2. envelope shapeとfield limit
3. version/kind dispatch
4. payload schema validation
5. domain validation
6. checksum/fingerprintとoperation identityの照合

各stageのinput、output、public error、次へ渡すmetadataを表にします。encoding不正をdomain errorに変換しません。

未知versionではsupported rangeを返すか、固定categoryだけにするかを脅威modelと結び付けます。未知kind、missing ID、oversize、checksum mismatchも分けます。

同じID・同じpayload、同じID・異なるpayload、異なるID・同じpayloadのそれぞれについてidempotency resultを示します。

提出物はschema、stage表、error taxonomy、8件以上のtest matrixです。roundtrip、truncated bytes、invalid encoding、unknown version/kind、oversize、schema/domain mismatch、checksum mismatchを含めます。

current Remlではvalidation levelを明記します。採点では最初の該当stageで停止し、errorから修正行動が分かることを確認します。

### 演習2: Frame decoder

4-byte length prefixとpayloadのincremental decoderを設計します。1回のreadが1個のframeに対応するとは仮定しません。

最低限、次のstateを持たせます。

- `NeedHeader { collected }`
- `NeedPayload { length, collected }`
- `FrameReady { payload }`
- `Failed { error }`
- `Closed`

transition表にstate、chunk/EOF、guard、次state、outputを記載し、header 0〜3 byte、payload途中、複数frame、空payloadを含めます。

lengthをdecodeした後、最大sizeと比較してからallocationします。上限超過、overflow、reserved lengthのerrorを決めます。

frame境界のEOFはnormal close、header途中のEOFは`TruncatedHeader`、payload途中のEOFは`TruncatedPayload`とします。failure後のstateもterminalにします。

提出物はstate/transition表、decoder pseudocode、chunking testです。同一frame bytesを1 byte刻み、header/payload境界、全量一括の各パターンで与え、同じpayloadへ到達することを確認します。oversize、途中EOF、2 frame連結、trailing bytesも含めます。

oracleは「errorになった」だけでなく、error category、consumed bytes、残buffer、allocation上限です。採点ではpartial inputをfailureにせず待機できること、EOFと一時的な空readを混同しないことを確認します。

### 演習3: URL policy

外部webhook URLのSSRF policyを設計します。validationと実際のconnect peerを結び付けてください。

次の順序をsequence図またはdecision tableで示します。

1. URLを構造としてparseする
2. scheme、userinfo、host、portを検査する
3. canonical hostをallowlistへ照合する
4. DNSで得た全addressを分類する
5. 検査済みaddressへconnectする
6. redirectごとに2〜5を再実行する

IPv4/IPv6のloopback、private、link-local、multicast、unspecifiedを扱います。mapped IPv6、数値表記、末尾dotもcaseにします。

DNS rebindingの時間窓をどう閉じるかと、検査済みaddress、実peer、pool reuseの関係を定義します。proxy authorityも分けます。

redirectではhop上限超過、downgrade、allowlist外host、private遷移を拒否し、credentialを別authorityへ転送しません。

提出物はpolicy表、sequence図、positive 2件/negative 8件以上のtest matrixです。localhost、metadata address、private IPv4、mapped IPv6、DNS answer変化、redirect chainをfixture化します。

採点ではvalidation関数が呼ばれたことではなく、拒否対象peerへconnectが一度も発生しないこと、failureがsecurity/config categoryでretryされないこと、auditへsecret URLを残さないことを確認します。

### 演習4: Retry table

retry decisionをpure tableとして設計します。invalid request、connection refused、503、timeout before/after sendを扱います。

列には次を含めます。

- error categoryとoperation phase
- request bytesが送信された可能性
- idempotency key/fingerprintの有無
- server hint
- attempt番号
- 残りdeadlineとglobal retry budget
- actionと停止理由

actionは`Reject`、`RetryAfter`、`QueryOutcome`、`StopBudget`など、次処理が一意になる語にします。boolでは不十分です。

invalid requestは停止します。connection refused/503は一時的categoryであり、かつbudget/deadline内の場合だけretryし、hintがdeadline後なら停止します。

before-send timeoutは未送信を証明できる場合だけretry候補です。after-sendは`QueryOutcome`とし、同じkey/fingerprintで照会・再送します。keyなしでは自動retryしません。

上限付きexponential delayとfull jitterを使い、乱数を固定したattempt sequenceを示します。global budgetも消費し、fresh requestを飢餓状態にしません。

提出物はdecision table、pure decision functionのpseudocode、12件以上のtable testです。deadline直前、budget 0、attempt上限、hint超過、key有無を境界caseにします。

採点では、同じinputに対して決定的なactionを返すこと、deadline/budgetを増やさないこと、after-send timeoutを確定失敗にしないことを確認します。

### 演習5: Idempotency store

key、fingerprint、state、保存されたresponseを持つidempotency protocolを設計します。concurrent requestとcrashを含むtransitionを示してください。

stateは`Absent`、`InProgress { owner, lease }`、`Completed { result }`、必要なら`FailedFinal`です。keyはcaller scopeへbindします。

次のcaseをdecision tableにします。

- keyなしのnew request
- 同じkey・同じfingerprintのcompleted
- 同じkey・同じfingerprintのin-progress
- 同じkey・異なるfingerprint
- lease切れのin-progress
- completed responseの読み出し失敗

new requestはunique constraintやconditional insertでsingle ownerをatomicに確立し、check-then-actを避けます。

completedにはresponseをreplayし、in-progressには待機/status/retry-afterを返します。同じkeyで異なるpayloadの場合は`IdempotencyConflict`です。

business writeとCompleted recordを同じtransactionでcommitするか、reconciliationを示します。write後のcrashとresponse lossを時系列で示します。

expiryはretry window、重複許容期間、retentionから決め、境界の再送policyを明示します。

提出物はschema、state diagram、decision table、concurrency/crash testです。同時開始、異なるpayload、owner crash、response loss、expiry境界を含めます。oracleはbusiness row、record、response、owner数です。

採点ではsingle owner、atomicity、conflict、in-progress応答、crash再開の整合を確認します。

### 演習6: Transaction boundary

session、idempotency record、audit outboxを一つのtransactionにまとめ、response loss後も回収できるunit of workを設計します。

use caseはsession/audit eventの意図を返し、adapterがbegin、connection、commit/rollbackを所有します。repository別のconnectionは避けます。

write順序を時系列で示します。

1. idempotency key/fingerprintのsingle ownerを確立する
2. session rowをinsertする
3. audit outbox rowをinsertする
4. idempotency recordへresult/receiptを保存する
5. commitする
6. commit後にresponseをencode/writeする

3つのrowの一部だけが公開される状態を禁止し、isolationと同一connectionが支えるinvariantを示します。

failure pointを各write、commit前後、rollback中に置きます。pre-commitでは3つのrowとも未公開、commit後のresponse lossは`CommitUnknown`です。

clientは同じIDで照会・再送し、serverはcompleted recordからreceiptを返します。未commitが確定したときだけretryします。

rollback failureではprimary errorを保持し、不確定ならin-doubtにしてconnectionを破棄します。

提出物はboundary図、pseudocode、invariant表、failure timeline、10件以上のtestです。oracleはsession row、record、outbox、receipt、connectionの処分です。

採点ではatomic visibility、commit unknownの回収、external audit deliveryのoutbox化、rollback failureの情報保持を確認します。

### 演習7: Migration

requiredな`owner_id`の追加をexpand、backfill、verify、contractに分け、old/new共存期間を設計します。

各phaseのentry、change、old/new behavior、evidence、exit、rollback/forward-fixを表にします。

拡張段階では、省略可能なフィールドを追加します。旧版の書き手は従来どおり書き込み、新版の書き手は新しいフィールドにも値を入れます。新版の読み手は値がなければ旧形式から読み取ります。

backfillはbounded batch、stable cursor、rate limit、checkpointを持ち、new writeを古いsnapshotで上書きしないpredicateを示します。

verifyはmissing count、参照整合、new reader、old writer停止を確認します。query、fingerprint、expected resultをartifactにし、row countだけで判定しません。

contractはmissing 0、new writer 100%、old writer停止、reader互換、restore確認の後です。cleanupを別stepにします。

各phaseへfailureを置き、backfill crash、verification mismatch、constraint失敗からの再開点を書きます。

提出物はtimeline、compatibility matrix、plan、backfill pseudocode、verification query、failure表です。dry run後のfingerprint driftは停止条件です。

採点ではold/new共存、bounded/restartable backfill、semantic verification、contract前の明示gateが揃っていることを確認します。

### 演習8: Failure fixture

4つのfailureをdeterministicに注入するtest planを作ります。random chaosではなく、発火点と順序を再現します。

各scenarioについて次を表にします。

- initial stateと入力
- failure point名と発火回数
- application/helperのcontrolled ordering
- expected public error/outcome
- final storage/protocol state
- cleanup/resource oracle
- seedまたはscript digest

HTTP truncated bodyでは宣言length、実bytes、切断位置を固定し、partialをsuccessにせずconnectionを破棄します。

UDP duplicateでは同じsender/sequence/payloadを二回送り、window内外を分けます。domain delivery回数、metric、window stateをoracleにします。

TCP partial frameではheader/payloadをchunkに分け、1-byte刻み、stall、途中EOF、2つのframeでdecoder stateとbuffer上限を確認します。

commit後・response前に切断し、client unknown/server completedの状態を作ります。同じIDでreceiptを回収し、business rowが1件であることを検査します。

発火が一回かretryごとかを明記します。real sleepに依存せずfake clock、barrier、scripted peerを使い、全task/helperを終了します。

提出物は4つのscenarioのfailure script、sequence図、oracle表、実行log schemaです。採点では同じscriptが同じtransitionで失敗し、最終state、error category、resource releaseをassertできることを確認します。

## 21. 解答

以下は一つの模範解答です。表面上同じ形式でなくても、演習で要求したcontract、negative case、state/resource oracle、evidence levelが整合していれば別解として評価できます。

各解答では、最終案だけでなく判断の分岐と却下理由を示します。current Remlのcheck-only境界はそのまま記載し、pseudocodeやmanual traceを実測結果として扱いません。

### 解答1

一例として、validationを次の六段階にします。原則は「最初に失敗した境界のerrorを返し、後段を評価しない」です。

| Stage | 成功output | Failure |
| --- | --- | --- |
| encoding/frame | decoded value | `DecodeError` |
| envelope shape | bounded `Envelope` | `EnvelopeSchemaError` |
| version/kind | selected decoder | `UnsupportedVersion` / `UnknownKind` |
| payload schema | typed payload | `PayloadSchemaError` |
| domain | domain command | `DomainError` |
| identity | key/fingerprint | `ChecksumMismatch` / `IdempotencyConflict` |

bytesは最初にencoding decoderへ渡します。truncated bytes、不正encoding、構文errorは`DecodeError`です。この時点でpayload fieldやdomain ruleを参照しません。

Envelopeとして読めた後、required field、field型、sizeを検査します。version/kind dispatchはpayload schemaの検査より前に行います。未知のmajor versionは`UnsupportedVersion`としてrejectし、未知のoptional fieldの扱いはversion contractで固定します。

payloadをtyped valueへ変換してから、minutes範囲やfield間の関係の違反を`DomainError`にします。schema failureをdomain errorへ写すと修正箇所が分からなくなるため避けます。

operation IDとfingerprintの照合結果は次のとおりです。

- 同じID・同じpayload: existing stateを返す
- 同じID・異なるpayload: `IdempotencyConflict`
- 異なるID・同じpayload: 別operationとしてpolicy判定

checksumはversionごとのcanonical bytesを対象にします。ただしchecksum mismatchをauthentication failureの代わりにはしません。

test matrixにはroundtrip、truncated、invalid encoding、unknown version/kind、oversize、schema mismatch、domain violation、checksum mismatch、同一ID異payloadを置きます。各caseで期待stageとerror variantを一つずつ固定します。

current JSON surfaceがcheck-onlyなら、この表はmanual/pure model oracleです。public runtimeでdecode済みとは書かず、fixtureのvalidation labelを併記します。

### 解答2

decoderは次のstateを持ちます。

- `NeedHeader { bytes[4], collected }`
- `NeedPayload { length, buffer, collected }`
- `Failed { error }`
- `Closed`

`FrameReady`は永続stateではなく、frameをemitするときのoutputとして扱います。主なtransitionは次のとおりです。

| 現在state | input | guard | 次state / output |
| --- | --- | --- | --- |
| `NeedHeader` | chunk | 4 byte未満 | headerへ追加して待機 |
| `NeedHeader` | chunk | 4 byte到達、length有効 | `NeedPayload` |
| `NeedHeader` | chunk | oversize/overflow/reserved | `Failed` |
| `NeedPayload` | chunk | length未到達 | payloadへ追加して待機 |
| `NeedPayload` | chunk | length到達 | frameをemitし`NeedHeader` |
| `NeedHeader(0)` | EOF | 常に | `Closed` |
| `NeedHeader(1..3)` | EOF | 常に | `Failed(TruncatedHeader)` |
| `NeedPayload` | EOF | 常に | `Failed(TruncatedPayload)` |

headerを4 byte集め、unsigned lengthを安全に変換し、最大sizeと比較してからpayload bufferを確保します。lengthが0なら空frameを即座にemitします。chunk内にframeの後続byteが残っていれば、同じ呼び出し内で次のheaderとして処理します。`Failed`と`Closed`はterminalです。

一時的な空readはEOFではありません。入力源が終了を明示したときだけEOF transitionを選びます。この区別がないと、遅いnetworkからの受信をtruncated frameと誤判定します。

testでは同じframeを全量一括で渡す場合と、1 byte刻み・header直後・payload途中で分割する場合とで、同じpayload、consumed bytes、空の残bufferになることを確認します。加えて空payload、二frame連結、二frame目の途中まで届くcase、oversize、headerやpayloadの途中でEOFになるcaseを置きます。oversize caseではpayload allocationが行われていないこともoracleにします。

### 解答3

policyは「URL文字列を許可した」ではなく「許可済みaddressへ接続した」までを一つの判断にします。

| 段階 | 許可条件 | 拒否例 |
| --- | --- | --- |
| parse | absolute URL、正規化可能 | malformed、曖昧な数値host |
| authority | HTTPS、userinfoなし、許可port | HTTP、credential埋め込み |
| host | canonical hostがallowlist一致 | suffix偽装、未許可host |
| resolve | 全addressがpublic許可範囲 | loopback/private/link-local等 |
| connect | 検査済みaddressが実peer | 再解決した別address |
| redirect | hopごとに同じ検査を通過 | downgrade、別authority |

hostは小文字化、IDN規則、末尾dotを含むcanonicalizationを一度だけ定義し、その結果をallowlistと照合します。IPv4/IPv6はloopback、private、link-local、multicast、unspecifiedを拒否します。IPv4-mapped IPv6はIPv4へ正規化してから同じ分類へ通します。

DNS resolverが返したaddressをすべて分類し、一つでもpolicy違反ならrequestを拒否します。通過したaddress集合からconnect先を選び、そのaddressをtransportへ固定します。接続後は実peerが選択集合に含まれることも確認します。これにより、validation後の再解決でprivate addressへ切り替わるrebinding窓を閉じます。connection poolを再利用するときも、元のauthorityと検査済みpeerの対応が一致する場合に限ります。proxy利用時はproxy peerと最終authorityの検査を別々に記録します。

redirectでは新しいURLに対してauthorityからconnectまでを再実行し、hop上限とvisited URL集合でloopを止めます。HTTPSからHTTPへのdowngrade、allowlist外host、private addressへの遷移を拒否し、`Authorization`やcookieを別authorityへ転送しません。

test matrixには許可hostのIPv4/IPv6をpositiveとして置き、localhost、metadata address、private IPv4、mapped IPv6、末尾dot偽装、DNS answer変化、redirect downgrade、redirect chainをnegativeにします。oracleはsecurity/config failure、connect試行0回、secretを除いたaudit fieldです。

### 解答4

decision functionはI/Oやsleepを行わず、観測値から次のactionを一つ返します。

| category / phase | 条件 | action | 停止理由 |
| --- | --- | --- | --- |
| invalid request | 常に | `Reject` | permanent |
| connection refused | budgetとdeadline内 | `RetryAfter(delay)` | — |
| 503 | hintが有効かつ期限内 | `RetryAfter(hint)` | — |
| 503 | hintなし、budget内 | `RetryAfter(delay)` | — |
| timeout before-send | 未送信を証明、budget内 | `RetryAfter(delay)` | — |
| timeout after-send | key/fingerprintあり | `QueryOutcome(key)` | result unknown |
| timeout after-send | keyなし | `RejectUnknown` | unsafe retry |
| retry候補 | budget 0またはattempt上限 | `StopBudget` | exhausted |
| retry候補 | delay後がdeadline以後 | `StopDeadline` | expired |

`decide(input)`はまずpermanent failureを除外し、送信phaseと冪等性情報を評価します。その後にattempt上限、global token、残りdeadlineを順に適用します。503の`Retry-After`も命令ではなく候補値です。期限を超えるhintは待たずに`StopDeadline`とします。

通常delayは`cap = min(maxDelay, base * 2^attempt)`、`delay = random(0..cap)`のfull jitterとします。overflowしない演算を使い、固定seedの例ではattempt 0〜3が`37ms, 84ms, 11ms, 603ms`のように再現できるようにします。決定時には必要token数を返し、実行側がglobal budgetから原子的に予約します。decision function自身がbudgetやdeadlineを増やしてはいけません。

after-send timeoutではserverが処理済みかもしれません。同じkeyとfingerprintでoutcomeを照会し、未確定なら同一identityでのみ再送します。keyなしの自動retryは重複副作用を生むため、callerへresult unknownを返します。

table testにはinvalid、refused、503 hint有無、before/after-send、key有無、budget 0、attempt上限、deadline直前、hint超過、固定乱数、global token競合を置きます。oracleはaction、delay上限、消費予定token、停止理由です。同一のinputと乱数値に対して常に同じactionを返すことも確認します。

### 解答5

recordの主keyは`(caller_scope, idempotency_key)`とし、`fingerprint`、`state`、`owner`、`lease_until`、`response`、`expires_at`を持たせます。fingerprintはcanonical requestから計算し、secret原文は保存しません。

| 現在状態 / 条件 | action | 応答 |
| --- | --- | --- |
| `Absent` | conditional insertでowner獲得 | 処理開始 |
| `Completed`、同fingerprint | 保存responseを読む | replay |
| `InProgress`、同fingerprint、lease有効 | ownerを変えない | 202/status |
| 任意、異fingerprint | stateを変えない | `IdempotencyConflict` |
| `InProgress`、lease切れ | compare-and-swapでtakeover | 処理再開 |
| `Completed`、response読出し失敗 | business処理を再実行しない | storage failure |

new requestのowner確立はunique constraintまたはconditional insert一回で行います。先に検索してからinsertするcheck-then-actでは、同時requestが二つともownerになり得ます。lease takeoverも、観測したownerと期限を条件に含むcompare-and-swapにします。

望ましいcommit境界は、business writeと`Completed { result }`への遷移を同じtransactionへ入れる形です。response本体が別storeなら、transaction内には結果参照とoperation versionを保存し、commit後に再構築できるようにします。business write後、Completed前にcrashし得る構成では、operation recordを先に永続化し、reconcilerがbusiness側のoperation IDを照合してCompletedへ収束させます。

response送信前後でprocessが落ちても、clientは同じkey/fingerprintで再送します。Completedならreplay、InProgressならstatusを返すため、business rowを増やしません。完了済みの応答だけを読み出せなかった場合は、処理を再実行せず、同じキーで応答の取得または状態の照会を行います。

expiryは最大client retry windowとresponse-loss検知時間より長くし、caller scopeごとに定義します。expiry直後の同keyをnew requestとして受けるなら重複が再発し得るため、business側のoperation ID保持期間も揃えます。

concurrency/crash testでは同時開始、同key異payload、owner crash、write直後crash、response loss、expiry境界を制御します。oracleは、ownerが常に一つであること、business rowが一つであること、record stateとresponseが整合すること、conflict時に副作用がないことです。

### 解答6

transaction境界はadapterに置き、session row、idempotency result、audit outbox rowを同じconnectionでcommitします。use caseは三つのwrite意図を返し、repositoryごとに別connectionを取得しません。

```text
begin
  claim(key, fingerprint)
  session_id = insert_session(command)
  insert_outbox(event_id, session_id, audit_payload)
  complete_idempotency(key, receipt(session_id, event_id))
commit
encode_and_write_response(receipt)
```

守るinvariantは次のとおりです。

| 観測状態 | session | idempotency | outbox |
| --- | --- | --- | --- |
| commit前 / rollback後 | 不可視 | 不可視 | 不可視 |
| commit済み | 1 row | `Completed` | 1 row |

各writeの失敗とcommit前の取消しではrollbackし、三rowの一部だけを公開しません。rollback自体も失敗した場合は元のerrorをprimaryとして保持し、rollback errorを付記します。transaction結果が不確定ならconnectionをpoolへ戻さず破棄し、operationをin-doubtとして扱います。

commitが成功してresponse writeだけ失敗した場合、server側は成功済みですがclientには結果が分かりません。clientは同じkey/fingerprintで照会または再送します。serverは`Completed` recordから同じreceiptを返し、sessionをもう一度作りません。commit呼び出しがtimeoutした場合も即座にrollbackしたりnew keyで再実行したりせず、まず同じidentityで結果を回収します。

outbox publisherはcommit後の別処理として未送信rowを読み、eventを配信します。database transaction内でnetwork送信を待つと、相手側だけ成功してrollbackする二重管理になります。publisherの再送は同じ`event_id`を使い、consumerもそのIDでdeduplicateします。

failure testはclaim、session insert、outbox insert、complete、commit直前、commit応答loss、response write、rollbackをそれぞれ落とします。oracleは三rowのatomic visibility、receiptの一致、session row一件、outbox event ID一つ、connectionの返却または破棄です。commit後response loss caseでは再送応答が元のreceiptと一致することも確認します。

### 解答7

migrationは次のgateで進めます。

| Phase | changeと共存behavior | exit evidence | failure時 |
| --- | --- | --- | --- |
| expand | nullable `owner_id`追加。old writerは未設定、new writerは設定 | schema fingerprint、双方のwrite test | schema changeを戻すか保持 |
| backfill | bounded batchでmissing rowを補完 | checkpoint、更新数、error数 | 同じcursorから再開 |
| verify | missing、参照整合、reader結果を検証 | expected query result、fingerprint | contractへ進まない |
| contract | required constraint、新readerへ固定 | old writer 0%、restore確認 | forward-fixを優先 |
| cleanup | fallbackと旧fieldを別変更で削除 | 利用0の証拠 | cleanupだけ戻す |

expand中のnew readerは`owner_id`があれば使い、missingなら旧関係から導出します。new writerは`owner_id`と旧表面をdual-writeし、old reader/writerを壊しません。deploy順はschema、互換reader、dual writerです。

backfillはstable primary-key cursor、batch size、rate limit、checkpointを持ちます。更新条件を`WHERE owner_id IS NULL`相当にし、読み取った古いsnapshotでnew writerの値を上書きしません。クラッシュ後は保存済みのチェックポイントから再開します。最後に処理したバッチを再実行する場合も、更新条件によってすでに値が入った行を上書きしません。対象集合のfingerprintがdry run後に想定外に変わった場合は停止します。

verifyでは`missing = 0`だけでなく、owner参照の存在、旧関係から導いた値との一致、new readerが返すdomain結果を調べます。verification artifactにはquery、parameter、expected result、実行時刻、schema/data fingerprintを残します。またtelemetryでnew writer 100%、old writer 0%を確認します。

contract gateはmissing 0、semantic verification pass、new writer 100%、old writer停止、reader互換、backup/restore確認の論理積です。constraint追加とcompatibility code削除を同時にしません。constraint追加後に問題が出た場合、単純rollbackでnew writeを失わないかを確認し、nullableへ戻すよりreader修正などのforward-fixを優先します。

failure testにはbackfill途中crash、同じbatch再実行、concurrent new write、verification mismatch、constraint追加失敗を置きます。oracleはcheckpoint、更新対象、new value preservation、各gateのpass/fail、再開phaseです。

### 解答8

四scenarioを次のfixtureへ固定します。

| Scenario | failure script | expected outcome | 最終state / cleanup |
| --- | --- | --- | --- |
| HTTP truncated | `Content-Length: 8`、3 byte送信後close | `TruncatedBody` | partial response非公開、connection破棄 |
| UDP duplicate | sender/sequence/payloadを同時刻に2回delivery | 2回目をduplicate扱い | domain delivery 1回、window更新 |
| TCP partial frame | header 4 byte、payload 2/5 byte後EOF | `TruncatedPayload` | decoder failed、buffer解放 |
| response loss | DB commit直後、response write前に切断 | client unknown | server completed、同じreceipt回収 |

HTTP fixtureはscripted serverのbarrierでheader送信、3 byte送信、closeの順序を固定します。clientが3 byteをsuccessとして公開しないこと、poolへ壊れたconnectionを戻さないことをassertします。script digestもlogへ残します。

UDP fixtureはfake clockを固定し、同じsender、sequence、payloadを二回transportへ渡します。重複window内ではdomain handler一回、duplicate metric一回、windowの最高sequence不変です。別caseでclockをwindow外へ進め、policyどおり新規またはexpiredとして扱うことも確認します。

TCP fixtureは同じframe bytesを1 byte刻み、header直後、payload途中に分割します。stallはinputなしとして待機し、明示EOFだけを`TruncatedHeader`または`TruncatedPayload`とします。二frame連結では一つ目をemitした後、二つ目途中のstateと残buffer上限をassertします。

transaction fixtureはcommit完了barrierの直後にresponse writerだけを失敗させます。client側はunknown、storage側はsession一件、idempotency `Completed`、outbox一件です。同じID/fingerprintで再送すると保存receiptを返し、business rowを増やしません。

failure injectorは`point`, `fire_on_attempt`, `times`を持ち、「全体で一回」か「各retryで一回」かを明示します。real sleepやschedulerの偶然性に依存せず、fake clockとbarrierで順序を作ります。oracleはpublic error、protocol/storage final state、attempt trace、open task/socket 0です。同じscript digestで同じtransitionへ到達することを反復testで確認します。

## 22. 用語集

この用語集は短い言い換えだけでなく、似た語との境界も示します。設計やreviewで迷ったときは、「何を保証する語か」と「何までは保証しないか」を確認してください。

### 転送形式と境界

**Protocol（プロトコル）**: messageの形式だけでなく、順序、成功、失敗、再送、終了条件を参加者が共有する契約です。JSON field一覧だけではprotocol全体になりません。timeout後に同じrequestを送ってよいか、closeを正常終了としてよいかもprotocolの一部です。

**Encoding（符号化）**: typed valueを転送・保存可能なtextまたはbytes表現へ写し、戻す規則です。UTF-8やJSON encodingは表現方法を決めますが、fieldの必須性や業務上の意味までは決めません。それらはschemaやdomain ruleの責務です。

**Wire representation（通信路上の表現）**: network上で実際に転送されるbytesと、その解釈規則です。program内の型名が同じでも、byte order、length、canonicalizationが異なればwire contractは異なります。debug表示をwire representationだと仮定しないでください。

**Frame（フレーム）**: byte stream上で1つのmessageの境界を示す単位です。length prefix、delimiter、固定長などで復元します。TCPの1回のreadは1つのframeを意味しないため、decoderはpartial header、partial payload、複数frameの連結を扱います。

**Schema（スキーマ）**: dataのfield、型、必須性、制約、version、compatibilityを表す契約です。encodingが「どうbytesにするか」を扱うのに対し、schemaは「どの構造を有効と認めるか」を扱います。domain ruleはschema validationと分けて後段に置くと、failureの修正先が明確になります。

**Partial I/O（部分I/O）**: readまたはwriteが要求量の一部だけを処理し、正常に返ることです。短いreadはEOFとは限らず、短いwriteも必ずしもfailureではありません。残量とdeadlineを持つloopで進め、途中cancel時のbufferとresource状態を決めます。

### 結果不明と再試行

**Result unknown（結果不明）**: callerがtimeoutやconnection lossを観測したものの、remote effectがcommitされたか確定できない状態です。「失敗した」こととは異なります。after-send timeoutでは、同一operation identityによる照会や再送で結果を回収します。

**Retry（再試行）**: failure後にoperationをもう一度試すpolicyです。errorが一時的というだけでは足りず、operation phase、deadline、attempt上限、global budget、backoff、idempotencyを合わせて判断します。actionはboolでなく停止理由や待機時間を含めます。

**Backoff（待機間隔制御）**: retry間隔を増やし、downstreamが回復する時間を確保するpolicyです。jitterは複数clientが同時に再試行する同期を崩します。backoffはretryを安全にするものではなく、安全性は分類、identity、budgetから得ます。

**Idempotency（冪等性）**: 同じoperationを繰り返しても追加の観測可能な変更を起こさず、一回分の結果へ収束する契約です。関数が同じ値を返すだけではなく、database row、通知、課金など、どのeffect scopeを一回分にするかを定義します。

**Idempotency key（冪等性キー）**: 重複requestを同一operationへ対応付け、保存済みresultを再生する識別子です。caller scopeとpayload fingerprintを伴います。同じkeyで異なるpayloadを受けた場合は新しい操作にせず、conflictとして拒否します。

**Correlation ID（相関ID）**: request、response、複数trace eventを対応付ける観測用識別子です。logを探す助けにはなりますが、single ownerや重複effect防止を直接保証しません。idempotency keyと同じ値を使う設計でも、二つの責務を別に記述します。

### 永続化と変更境界

**Transaction（トランザクション）**: 複数の変更を、commitまたはrollbackされるatomicな操作単位へ束ねる境界です。同じdatabase transactionに含めるには、repository群が同じconnectionとtransaction contextを共有する必要があります。外部network送信は通常このatomicityの外側です。

**Commit point（確定点）**: それ以降、callerのfailureやcancelが起きても、外部変更を単純に未実行へ戻せない境界です。commit後、response前に切断されると、serverは完了、clientはresult unknownになります。API設計ではこの境界の前後をfailure timelineに記します。

**Rollback（ロールバック）**: 未commitのtransaction内の変更を取り消す操作です。外部へ送信済みのemail、event、remote requestを一般にundoするものではありません。rollback自体が失敗したときはprimary errorを保持し、結果不確定なconnectionを破棄します。

**Migration（移行）**: schemaとdataを旧versionから新versionへ段階的に移す運用です。expand、bounded backfill、semantic verify、contract、cleanupを分けます。rollbackだけを安全策とせず、backup/restore、checkpoint、forward-fix、old/new共存条件を準備します。

### Securityとevidence

**SSRF（Server-Side Request Forgery）**: attackerが制御できるURLなどを通じ、serverに意図しないinternalまたはexternal destinationへrequestさせる脆弱性です。host文字列の検査だけでなく、DNSで得たaddress、実connect peer、redirect先を同じpolicyへ結び付けます。

**Loopback test（ループバックテスト）**: local host内の実socketでclient/server接続を検査するintegration testです。partial I/O、close、port lifecycleなどを確認できます。一方でinternet経路、production DNS、TLS trust、proxy、外部serviceの挙動までは証明しません。

用語を使うときは、public API、実装、test、運用artifactのどこでその契約を確認できるかも併記してください。たとえば「retry対応」だけで終えず、decision table、budget、after-send case、failure testを指せる状態がreview可能な説明です。

## 23. よくある誤解

外部境界の障害は、短い標語だけで判断すると逆の結論へ進みやすい領域です。この章では八つの誤解を、誤りである理由、危険になるfailure timeline、置き換える判断、確認artifactの順に解きほぐします。

重要なのは、APIが成功を返した事実とremote effect、timeoutと失敗、transportとmessage境界、rollbackと外部effectを分けることです。「常に安全」「必ず失敗」のような断定を避け、operation phase、identity、final state、evidenceから結論を選んでください。

### 23.1 「send成功なら相手が処理した」

socketのsend/write成功が証明するのは、多くの場合、指定bytesをlocal transportへ受け渡したことまでです。peer processが読み、messageをdecodeし、domain処理をcommitしたことまでは証明しません。

次のtimelineではsendが成功してもeffectはありません。

1. clientがlocal bufferへrequest bytesを書き終える
2. networkが途中で切れる
3. serverは完全なframeを受け取れず破棄する

逆にserverがcommitした後、responseだけが失われることもあります。この場合はclientがtimeoutを観測してもeffectは存在します。したがってsend結果を「処理済み」「未処理」のどちらへも直接写せません。

application処理の完了はresponse、ack、receiptなどprotocol上の証拠で判断します。ただし、その証拠自体もlossし得ます。副作用を持つoperationにはidempotency keyとstatus照会を用意し、同じidentityから保存済みreceiptを回収します。

reviewでは、send成功時点、server commit point、response観測時点をsequence図で分けます。testではcommit前切断とcommit後response lossを別fixtureにし、前者はrow 0件、後者はrow 1件かつ同じreceiptになることを確認します。

### 23.2 「timeoutなら失敗」

timeoutが直接示すのは、callerの待ち期限までに期待した観測を得られなかったことです。remote operationが未実行、失敗、実行中、commit済みのどれかは、timeoutだけでは決まりません。

before-send timeoutでrequest bytesを一切渡していないことが証明できるなら、effectは未発生です。一方、after-sendやcommit応答待ちのtimeoutではresult unknownです。serverがcommitした直後にresponseが遅れれば、callerはtimeout、serverはcompletedになります。

そのためerrorには少なくともoperation phase、bytes送信可能性、operation IDを残します。副作用を持つrequestを新しいIDでblind retryすると、二つのoperationとして処理され得ます。同じidempotency key/fingerprintでstatusを照会し、Completedならreceiptを回収し、未開始が確定した場合だけ安全なretryへ進みます。

testではfake clockでbefore-send、during-send、after-commitの期限切れを分けます。oracleには`Timeout`という表面名だけでなく、server row数、idempotency state、次のactionが`RetryAfter`か`QueryOutcome`かも含めます。「timeoutを返したのでrow 0件」というassertは置きません。

### 23.3 「retryable=trueならretry」

`retryable=true`のようなmetadataが示せるのは、そのfailure categoryが一時的である可能性までです。今このrequestをもう一度送って安全か、待つ時間があるか、system全体が再試行を受け入れられるかは別の判断です。

decisionには少なくともoperation phase、送信済みの可能性、idempotency key、attempt上限、残りdeadline、request単位とglobalのbudget、server hintを入力します。after-send timeoutでkeyがなければ、一時的なnetwork errorでも自動retryは危険です。503がretry候補でも、`Retry-After`がdeadline後なら停止します。

多数のclientが同時にretryすると、回復中のdownstreamへさらに負荷を加えるretry stormになります。exponential backoffとjitterは集中を緩和しますが、無制限retryを正当化しません。global token、concurrency上限、circuit状態でfresh requestの容量を守ります。

したがってmetadataはpure decision tableへの入力にし、出力を`RetryAfter`、`QueryOutcome`、`StopBudget`、`StopDeadline`などへ分けます。testでは同じ一時errorに対し、budget有無、key有無、before/after-sendでactionが変わることを確認します。review artifactはerror型のboolではなく、このtableとbudget ownershipです。

### 23.4 「JSONなら互換」

JSONが決めるのはobject、array、string、numberなどの表現規則です。producerとconsumerが同じfield、型、必須性、単位、version意味論を共有することまでは保証しません。両側でparseできても、contractが互換とは限りません。

たとえばoptional fieldの追加でも、consumerがunknown fieldを拒否すれば壊れます。integerとして送った大きなIDがconsumerのnumber表現で丸められることもあります。`duration: 60`の単位を秒から分へ変えれば、JSON型は同じままsemantic breakになります。missing、`null`、空配列の意味も明文化が必要です。

compatibilityはproducer/consumer matrixで確認します。old reader/new writer、new reader/old writerのfixtureを用意し、unknown field、field欠落、number境界、enum追加、unit、default、canonicalizationをtestします。major versionが異なる場合は、parse後に誤ったdecoderへ進まず`UnsupportedVersion`で停止します。

review artifactにはencoding名だけでなく、schema version、unknown-field policy、required/default規則、numeric range、unitを記録します。「JSONを採用したので後方互換」という説明はevidenceになりません。実際のold/new payloadと期待するdomain valueをcontract testへ固定して初めて互換性を評価できます。

### 23.5 「TCPならmessageが届く」

TCPがapplicationへ提供するのは順序付きのbyte streamです。送信側が一回のwriteで渡した範囲と、受信側が一回のreadで得る範囲は一致しません。message境界、schema validation、peerのdomain処理、commitはapplication protocolが担います。

length prefix 4 byteとpayload 100 byteを送っても、receiverはheaderを2 byteずつ、payloadを複数chunkで読むかもしれません。反対に、2 message分を一回で受け取ることもあります。decoderは残bufferとstateを持ち、完全なframeだけをemitします。短いreadをmessage末尾とみなしてはいけません。

EOFも位置で意味が変わります。frame境界ならnormal close、header途中なら`TruncatedHeader`、payload途中なら`TruncatedPayload`です。temporaryな空readやtimeoutをEOFと混同せず、oversize lengthはallocation前に拒否します。

さらに、bytesがpeer kernelへ届いてもapplicationが処理したとは限りません。process crashやvalidation failureはtransport delivery後にも起きます。必要ならresponse、receipt、idempotency recordでapplicationの処理結果を確認します。

testでは同一frameの全量一括、1 byte刻み、header/payload境界での分割に加え、2 frame連結と途中EOFも置きます。oracleはpayloadだけでなくconsumed bytes、decoder state、残buffer、allocation上限、resource cleanupです。

### 23.6 「UDPは一回送れば一回届く」

UDPのsend成功は、一つのdatagramをlocal transportへ渡したことを示します。宛先applicationへ必ず一回届くことは保証しません。経路やbuffer状態によってlossし、application側の再送によってduplicateになり、異なる経路や待ち行列によってreorderする可能性があります。

「一回送信した」というsender側のeventと、「一回だけdomain処理した」というreceiver側のeffectは別です。重複effectを避けたい場合はsender identityとsequence numberをprotocolへ入れ、receiverがbounded dedup windowを持ちます。ただしwindow外の古いdatagram、process restart後のstate、複数senderのscopeを定義しなければ保証は曖昧なままです。

delivery確認が必要ならackとretryを追加します。しかしack loss時にはsenderが再送するため、receiverのdedupが必要です。順序が必要ならsequenceとgap policyを加えます。これらをすべて自作するより、要件に合う別transportや既存protocolを選ぶ方が適切な場合もあります。

testではfake transportでloss、duplicate、reorderを決定的に注入します。oracleは受信callback回数ではなく、domain delivery回数、dedup metric、window state、ack/retry traceです。positiveなloopback一回だけでは配送保証を証明できません。

### 23.7 「rollbackで元通り」

rollbackが取り消せるのは、原則として同じtransaction内でまだcommitされていない変更です。commit済みrow、別serviceへ送ったrequest、配信済みemail、observerが読んだeventを、database rollbackだけで未発生にはできません。

たとえばtransaction中にaudit serviceへnetwork送信し、その後database writeが失敗したとします。rollbackしてもaudit eventは相手側に残ります。反対に先にdatabaseをcommitし、event送信だけ失敗すればbusiness rowだけが残ります。外部送信をtransaction内で待つ構成は、この二つのpartial failureを隠せません。

database変更と、outbox rowとしてのevent発行意図を同じtransactionへcommitし、publisherがcommit後に配信します。publisher retryは同じevent IDを使い、consumerがdeduplicateします。既に公開されたeffectを打ち消す必要がある場合は、rollbackではなく意味を持つcompensation operationを設計します。それでも過去の観測まで消えるわけではありません。

commit応答が失われた場合、rollbackを重ねるのではなくresult inquiryで確定状態を回収します。rollback自体が失敗したときはprimary errorを保持し、結果不確定なconnectionを破棄します。

reviewではeffectごとにtransaction内外、commit point、observer、取消方法を表にします。testは書き込み・コミット・アウトボックスの配送の各失敗と、応答の消失を試し、final row、event、receipt、connection処分をassertします。

### 23.8 「loopback passならnetwork完成」

loopback testは、同じhost内で実socketを開き、clientとserverがbytesを交換できることを示す強い局所証拠です。binding、connect/accept、partial I/O、close、resource cleanupを実際のruntime経路で検査できます。しかしproduction network全体を通った証拠ではありません。

loopbackでは通常、external DNS、TLS certificate chain、proxy認証、firewall、NAT、MTU差、internet latency、remote service policyを通りません。IPv4 loopback passからIPv6 targetを、HTTP helper passから別のpublic APIを推論することもできません。target、transport、address family、TLS有無が変わればclaimも変わります。

evidenceには実行command、source artifact、target address、成功値、failure oracle、resource oracleを記録し、claimを「local TCP lifecycle」のように限定します。production pathの保証が必要なら、stagingのDNS/TLS probe、contract test、controlled failure、運用telemetryを別laneで追加します。

またpositive caseだけではerror分類やcleanupを証明できません。途中EOF、connection refused、deadline、cancel、oversizeなどをloopbackまたはscripted peerで注入し、public errorとsocket/task終了をassertします。

reviewでは「network対応済み」という一語を避け、どのsurfaceをどのtestが支えるかをevidence matrixにします。未検証のDNS/TLS/proxy欄はunknownとして残し、局所passを全体passへ昇格させません。

## 24. API/Source Review Guide

外部境界の変更は、一つのAPI定義だけを見ても影響範囲を判断できません。このguideでは、公開registry、runtime owner、current contractを示すreport、実装変更の影響を同じreview packetへ集めます。

reviewの目的は「関連fileを読んだ」ことではなく、source of truth、生成物、test/evidence、consumerを結び付け、変更後も同じcontractを保つかを判定することです。各参照にはpathとsymbolだけでなく、何を証明し、何を証明しないかを記録してください。

### 24.1 Registry

registryは公開名と型signatureのsource ownerです。reviewではnetwork、JSON/encoding、databaseの各registryから、変更対象のsymbolだけでなく関連するconstructor、method、error、generic constraintを辿ります。

| 面 | 主な確認対象 | 得られる証拠 |
| --- | --- | --- |
| net registry | URL parse/build/to_text、client/request、TCP/UDP signature | 公開名、引数、戻り値、error表面 |
| json registry | value constructor、parse/stringify | JSON型表現と変換signature |
| encode registry | schema operation、encode/decode | 型付けされた変換表面 |
| db registry | connection/transaction、migration scheme | 永続化・migrationの公開contract |

最初にsymbolの正準名とowner fileを記録し、aliasやhistorical名を区別します。次に引数の型、optional/default、effect/capability、error union、generic constraintを表へ転記します。関連symbolが別registryへ分かれる場合はlinkを張り、同じ概念を別々のcontractとして読まないようにします。

ただしregistryに名前があることは、runtime symbolが実装され、executorへ接続されている証拠ではありません。source typingが通ってもpublic runが`unknown symbol`やunsupported operationになることがあります。review packetにはregistry excerptとfresh public probeを並べ、typing surfaceとexecution surfaceを別欄にします。

generic type parameterも「任意の型をruntimeでencodeできる」という保証ではありません。実装がprimitive、特定record、check-only validationに限られる場合があります。constraintだけでなく、runtime dispatch、supported type matrix、negative caseを確認します。

変更reviewでは、削除・rename・signature変更がparser/type checker、runtime owner、docs/example、fixtureへ波及するかを検索します。合格条件は「registryを読んだ」ではなく、public contractの各要素にownerと、execution evidenceまたは明示的な未実装statusがあることです。

### 24.2 Runtime owner

runtime ownerのreviewでは、公開symbolからexecutor、transport/helper、final stateまで実際の経路を辿ります。test名や`pass`表示だけでなく、fixture input、発火点、value/error/resource oracleを読みます。

URL roundtrip testでは、入力文字列と出力文字列の一致だけを見ません。parse後の構造、normalization規則、末尾dotやencoding、`to_text`後の再parse、invalid caseを確認します。正規化によって表記が変わる場合は、string equalityではなく構造上の同値をoracleにします。

HTTP failure testでは、scripted peerが送るraw status line、header、宣言されたlength、実際のbody、切断位置を読みます。期待されるdiagnostic category、partial responseの非公開、connectionの破棄、secretを含まないauditまで揃っているかを確認します。単に「malformed response test」があるだけでは、どの層で止まったか分かりません。

TCP/UDP testではhelperのbind address、readiness同期、送受信順序、application/helper両方のexit status、socket closeを見ます。fixed sleepだけで起動順を作るtestはraceを隠すため、readiness signalやbarrierを使います。UDPならloss/duplicate/reorder、TCPならpartial frame/EOFを注入できるかも確認します。

runtime supportのclaimは、sourceとtargetを固定したfresh public runで裏付けます。内部unit testだけが通る場合はinternal surfaceと記録し、公開CLI/API supportへ昇格させません。check-only validationもruntime executionとは分けます。

review packetにはentry symbol、executor owner、fixture digest、実行command、expected value/error、resource oracle、targetを一行にまとめます。変更後は同じpacketでpositive/negative caseを再実行し、symbol接続だけでなくfailureとcleanupのcontractが保たれることを判定します。

### 24.3 Report current contract

summaryやjudgment reportは、その時点で何をcurrent truthとしたかを示す運用artifactです。reviewでは結論の`pass`だけでなく、scope、owner、source/target、実行command、value/error/resource oracle、deferred、next focusを読みます。

まずreportの対象surfaceとeditionを確認します。同じHTTPでもGET/POSTのrequest/response lifecycle、response headerのrich behavior、TLS、redirectではownerと証拠が異なります。HTTP owner finalizationがGET/POST中心なら、header操作や全method対応まで完了したとは一般化しません。deferred項目には理由、owner、再開条件が必要です。

schema build reportが示すのは、指定targetとfeatureでartifactをbuildできたことです。runtime decode、arbitrary generic type、migration semantic verificationを自動的には証明しません。build command、feature set、artifact hashを記録し、execution evidenceは別laneへ置きます。

migration reportではpayload型やlink形態もcontractの一部です。たとえばString payloadとfeature付きstaticlibを使ったfixtureなら、その構成を明記します。そこからbinary payload、別link mode、production databaseへclaimを拡張しません。plan、dry run、verification query、restore evidenceも別々に読みます。

reportが古い場合はcurrent sourceとfresh probeを優先し、差分をdriftとして記録します。歴史的な成功を現行contractへそのまま転載しません。逆にcurrent reportがcheck-onlyと明示するなら、runtime failureを隠さずevidence levelを維持します。

review packetには各claim、supporting report、直接source、fresh check、非保証、deferred ownerを一行ずつ対応させます。合格条件は、current truthが再現可能なevidenceに支えられ、deferredを完了扱いしていないことです。

### 24.4 Implementation change impact

実装変更のreviewでは、変更fileから外向きのconsumerを追うimpact matrixを作ります。最低限、registry/type surface、MIR/IR lowering、runtime executor、adapter/helper、example、evidence report、本文を行にし、変更有無と再検証commandを記録します。

public MIR operationが新しくexecutorへ接続された場合は、compileできることの確認だけで終えません。該当するB001〜B005のpublic caseをrunし、成功output、failure category、最終state、resource cleanupのoracleを追加します。以前check-onlyだったcaseがruntimeへ昇格するなら、本文とevidence matrixのlevelも同じchangeで更新します。

net signatureやcapabilityが変わる場合は、callerが渡すauthority、destination、deadline、cancel token、戻りerrorが変わらないかを確認します。registry、runtime dispatch、charter、example、failure fixtureのどれか一つだけを変えるとcontract driftになります。旧signatureを残す場合はcompatibility期間とremoval gateも記録します。

migration featureがdefaultで有効になったことは、supported data/modelの範囲が広がった証拠ではありません。String payloadとstaticlib fixtureだけが検証済みなら、そのclaimを維持します。generic record、binary payload、別database、dynamic linkを主張するには、それぞれの実行caseとsemantic verificationが必要です。

変更後はpositive testだけでなく、unknown symbol、unsupported type、partial I/O、commit unknownなど近接するnegative caseを再実行します。実行できないlaneはpending/deferredのままownerと再開条件を残します。

reviewのexit conditionは、impact matrixの各変更行にsource diff、test/evidence、docs更新が揃い、scope外へclaimを広げていないことです。公開behaviorが変わらない内部refactorでも、代表的なpublic probeで非退行を確認します。

## 25. Failure Timeline Appendix

同じ`Timeout`や`ConnectionClosed`でも、failureが起きた位置によってremote effectと安全な次actionは変わります。この付録では一つのrequestを、送信前、送信中、server処理中、commit後、response中、local記録前、shutdown競合の七phaseに分けます。

各phaseで、callerが観測するerror、request bytesの送信可能性、server state、operation identity、retry/照会判断、resource cleanupを確認します。目的は原因を推測することではなく、観測できない部分を`unknown`のまま保ち、危険なblind retryやresource leakを避けることです。

### A. Before send

このphaseにはURL parse、capability検査、DNS/address policy、pool admission、connectが含まれます。request bytesをtransportへ渡す前に停止したことが証明できれば、remote application effectは未発生です。

ただしfailure categoryは一つではありません。malformed URL、禁止scheme、allowlist違反、private addressはconfig/security failureであり、retryしても入力が変わらなければ成功しません。connection refused、temporary DNS failure、pool capacity不足は一時的なfailureの候補ですが、deadlineとglobal budgetの範囲内でのみretryします。

timelineは次のように記録します。

| 観測 | 確定できること | 次action |
| --- | --- | --- |
| parse/policy拒否 | bytes未送信 | `Reject` |
| pool admission timeout | bytes未送信 | budget内なら待機 |
| connect refused | request bytes未送信 | policyで`RetryAfter` |
| connect結果不明 | application bytesは未送信でもtransport state不明 | socket破棄、再評価 |

「before send」はapplication request bytesの境界です。DNS queryやTCP handshakeのpacketがnetworkへ出ていないという意味ではありません。security auditにはsecret URL全文を残さず、canonical host、policy rule、address classを記録します。

testではmalformed URL、SSRF拒否、DNS failure、refused、pool full、deadlineを決定的に注入します。oracleはrequest writer呼出し0回、server application handler 0回、socket/task cleanup、分類されたpublic errorです。retry caseでも新しいoperation identityを作る必要はありませんが、attemptとbudget消費はtraceへ残します。

### B. During send

write途中のtimeout、cancel、connection lossでは、headerやbodyの一部がpeerへ届いた可能性があります。clientの`written` byte数はlocal transportへ渡した量であり、serverが読んだ量ではありません。serverがframeを破棄したか、requestをparseしたか、effectをcommitしたかはunknownです。

idempotency keyがheader前半に含まれていても、serverがそのkeyを永続化したとは限りません。反対にclientがwrite完了を観測する前に、serverが完全なrequestを読み終えている場合もあります。したがってpartial byte countからremote resultを推測しません。

安全な次actionはoperation contractで決めます。

| 条件 | action |
| --- | --- |
| read-onlyで再実行安全 | deadline/budget内で同一requestをretry |
| effectあり、key/fingerprintあり | `QueryOutcome`または同一identityで再送 |
| effectあり、identityなし | callerへresult unknown |
| protocolがpartial requestを明示拒否 | connectionを再利用せず、新接続でpolicy判断 |

cancel時はwriter taskだけでなくsocket ownershipとbufferを終了状態へ収束させます。途中まで書いたconnectionは、poolへ戻すと次のrequestとの境界が壊れるため破棄します。retryする場合も元のdeadlineとglobal budgetを引き継ぎます。

testではheader 1 byte後、header完了後、body途中、全bytes送信直前へfailure barrierを置きます。server handler呼出し0/1の両caseを許容するのではなく、scriptごとにcontrolled orderingを固定します。oracleはclient error、server record、idempotency state、再送action、socket/task cleanupです。

### C. Server processing

serverがrequestを受理し、operation recordを`InProgress`にした後、worker crash、deadline、dependency failureが起きるphaseです。clientから見るとresponse前ですが、serverにはownerと途中stateが存在します。duplicate requestを別operationとして開始してはいけません。

同じkey/fingerprintのrequestは現在のoperationへjoinし、202/status、待機、保存済みresultのいずれかを返します。異なるfingerprintなら`IdempotencyConflict`です。ownerはleaseを持ち、期限内は一つだけです。lease切れ後のtakeoverは、観測したowner/versionを条件にしたcompare-and-swapで行います。

business write前のfailureなら、transaction rollbackとoperation stateを整合させます。次に再開可能なら`InProgress`を残してlease回収へ渡し、入力が永久に不正なら`FailedFinal`にします。business writeとoperation completionを別transactionにすると、effectだけ存在してrecordがInProgressのままになるため、同一transactionまたはreconciliation可能なoperation IDが必要です。

dependency timeout時も、downstreamへrequestを送信済みならその結果がunknownかもしれません。server内部のretryも元のoperation identity、deadline、budgetを引き継ぎます。worker cancelだけでdownstream effectを未実行と断定しません。

test timelineではclaim後、business write前、write後commit前、dependency送信後へbarrierを置きます。同時duplicate、owner crash、lease expiry、異payloadも加えます。oracleはactive owner 1、business row 0または1、operation state、lease/version、join response、task/connection cleanupです。

recovery supervisorはin-progress一覧を無制限にscanせず、期限indexとbounded batchを使います。再開traceには元owner、new owner、operation ID、recovery reasonを残し、secret payloadは記録しません。

### D. After commit before response

このphaseはresult unknownの中心例です。serverではbusiness change、idempotency `Completed`、outbox eventがcommit済みですが、responseのencodeまたはwriteはまだ完了していません。ここでconnectionが切れると、clientは成功を観測できなくてもeffectは確定しています。

serverはcommit transaction内に、再構築可能なreceiptまたはresult参照を保存します。同じkey/fingerprintの再送にはbusiness処理を繰り返さず、Completed recordから同じreceiptを返します。response本体が別storeにある場合も、読出し失敗を理由にbusiness writeを再実行しません。

clientはtimeoutを`Failed`へ潰さず、local operationを`Unconfirmed`として残します。次actionは新しいIDでのretryではなく、同じoperation IDによるstatus inquiryまたは再送です。Completedを受け取ればlocal recordをconfirmedにし、serverにrecordがなければpolicyに従って再開します。照会自体がtimeoutした場合もunknownを維持します。

outbox publisherはserver commit後にeventを配信します。client responseの成否とoutbox deliveryを結び付けないため、response lossでもaudit/eventは通常どおり進みます。consumerはevent IDでdeduplicateします。

fixtureはtransaction commit完了barrierの直後、response writerだけを失敗させます。oracleはserver business row 1、idempotency Completed 1、outbox 1、client Unconfirmed、再送後もbusiness row 1、同一receiptです。application/server双方のtraceには同じoperation IDを残します。

このphaseを「timeoutだからrollback」と扱うと、既にcommit済みのeffectと矛盾します。rollbackは呼ばず、result inquiryとreplayで観測を収束させます。

### E. During response

status line、header、bodyの途中でconnectionが閉じるphaseです。client側では`TruncatedHeader`、`TruncatedBody`、decode failureなどのtransport/protocol errorになります。しかしserverはresponse生成前にeffectをcommitしていることが多く、application resultはunknownのままです。

partial responseを成功valueとして公開してはいけません。宣言された`Content-Length`より短いbody、途中で終わるframe、不完全なJSONは全体をfailureにし、そのconnectionをpoolへ戻しません。streaming responseで既にitemを公開するcontractなら、何番目まで確定したかとresume tokenを別途定義します。

status codeだけ届いた場合も、そのcodeを最終結果として扱えるかはprotocol次第です。header/bodyにreceiptやerror detailが必要ならresponseは未完です。逆にbody decode failureを理由に、server effectまで失敗と断定しません。

副作用requestでは元のidempotency key/fingerprintでstatusを照会するか、同一identityで再送してCompleted responseをreplayします。新しいoperation IDでbody取得をやり直すと別effectを作る危険があります。読み取り専用の要求なら、元の期限と再試行予算の範囲で要求全体を再実行できます。

scripted peer testではstatus途中、header途中、宣言8 byteに対する3 byte body、完全body後closeを分けます。server側commit有無もbarrierで固定します。oracleは公開valueなし、分類error、server row、次action、connection破棄、buffer/task cleanupです。

auditにはpartial bodyやsecret headerをそのまま残さず、received/expected length、stage、operation ID、peer categoryを記録します。

### F. After response before local record

clientが完全なsuccess responseをdecodeした後、local receiptやcheckpointを永続化する前にcrashするphaseです。serverはcompleted、network responseも到達済みですが、再起動したclientは成功を覚えていません。process memoryの成功だけをdurable completionにしてはいけません。

request送信前にlocal outboxへoperation ID、fingerprint、state=`Pending`を保存しておきます。responseを検証したら、同じrecordを`Confirmed { receipt }`へidempotentに更新します。crashが二つのwriteの間に起きても、startup scannerはPending operationを見つけられます。

startup recoveryでは新しいIDでoperationを作らず、元のIDでstatus inquiryまたは再送を行います。serverのCompleted recordから同じreceiptを取得し、local updateを再実行します。既にConfirmedなら同じreceiptのupdateはno-op、異なるreceiptならconsistency errorとして停止します。

local databaseのtransactionが使える場合は、domain側のlocal stateとreceipt updateを一つのunit of workにまとめます。別storeの場合はreconciliation keyとcheckpointが必要です。receipt保存失敗を理由にremote effectをcompensateするかどうかは、別のbusiness policyです。

fixtureはresponse decode完了barrierの直後、local write直前、local commit応答直後へcrashを置きます。再起動後にscannerを実行し、server business row 1、operation Completed、local receipt 1、重複local effect 0になることをassertします。scannerを二回走らせても同じstateへ収束することも確認します。

traceにはoperation ID、response digest、local transition、recovery attemptを残します。responseにsecretが含まれる場合はdigestと必要なreceipt fieldだけを保存します。

### G. Shutdown race

shutdown request、cancel通知、remote commit、response completionが同時期に起きるphaseです。cancelを要求した時刻だけでoperationを`Cancelled`へ書き換えると、その直前または直後に届いたterminal resultを失う可能性があります。

state transitionには優先順位を持たせます。検証済みsuccess responseやserver Completed evidenceがあれば`Confirmed`を採用します。未送信が確定したcancelは`Cancelled`にできます。送信済みで結果を確認できない場合は`Unconfirmed`です。terminal stateから古いcancel callbackで巻き戻さないよう、operation versionまたはcompare-and-swapを使います。

shutdownは次の順で進めます。

1. 新しいadmissionを停止する
2. active operationへ共通deadline付きcancelを通知する
3. terminal responseとlocal state updateをdrainする
4. Unconfirmed operationをdurable outboxへflushする
5. connection、timer、worker/helper taskをjoinする
6. resource count 0を確認してruntimeを停止する

deadlineまでに終わらないoperationをmemoryから捨てず、operation ID、fingerprint、phase、last evidenceを保存します。再起動後は同じidentityで照会します。socketを先にcloseする場合も、closeがremote effectを取り消すとはみなしません。

race testはfake clockとbarrierで、cancel先行、response先行、同時、commit後response前、local update中を固定します。oracleは最終stateが一つ、terminal evidenceの優先、outbox durability、重複callback無視、open socket/timer/task 0です。helper側のexit statusも待ち、test processの終了だけをcleanupの証拠にしません。

auditにはshutdown generation、operation ID、最後に採用したevidence、join結果を残します。secret payloadやraw responseは記録しません。

## まとめ

network programの中心は、遠隔APIを呼ぶsyntaxではなく、不確実な境界へ観測可能な契約を置くことです。設計を始めるときは、次の四つを一つずつ分けてください。

1. 何を送るか: domain value、schema、version
2. どう表すか: encoding、bytes、frame、message
3. どこへ作用させるか: URL、authority、resolved address、connect peer
4. 何を成功と呼ぶか: transport、acceptance、commit、response、local confirmation

URLをparseできてもnetwork effectは起きていません。TCP connectが成功してもapplicationはrequestを受理していません。sendが成功してもremote commitは証明されません。HTTP responseもtransport、status/header、body framing、decode、domain outcomeを段階化すると、failureの修正先とretry判断が明確になります。

### Failureを位置で読む

同じtimeoutでも、before-sendとafter-commitでは意味が逆になります。before-sendで未送信を証明できれば、effectは未発生です。during-send、server processing、during-responseではremote stateがunknownです。after-commit before-responseではserver effectが確定し、clientだけが未確認です。response受領後、local記録前のcrashでは、server結果を同じoperation IDで再取得します。

この違いをerror名一つへ潰さず、operation phase、送信可能性、server/local state、identity、次のaction、resource状態をtimelineに残してください。観測できない部分は推測せず`unknown`とし、status inquiryやreconciliationで収束させます。

### Retryとidempotencyをpolicyにする

retryは`retryable` flagへ従うloopではありません。failure category、operation phase、残りdeadline、attempt上限、global budget、backoff/jitter、server hint、idempotencyを入力とするpolicyです。出力もboolではなく、`Reject`、`RetryAfter`、`QueryOutcome`、`StopBudget`、`StopDeadline`のように次の処理と停止理由を表します。

idempotency keyは単なるrequest IDではありません。caller scope、canonical payload fingerprint、operation state、保存resultを持つrecordです。conditional insertでsingle ownerを確立し、同じkey・同じpayloadはjoin/replay、同じkey・異なるpayloadはconflictにします。crash recovery、lease takeover、expiryもeffect scopeに合わせて設計します。

### Transactionと外部effectを分ける

transactionはdomain use caseのatomic boundaryをadapterへ写します。business row、idempotency result、outbox eventを同じconnectionでcommitし、response writeはcommit後に行います。response lossとstorage commitは別のoutcomeです。commit済みなのにclientがtimeoutするresult unknownを、rollbackや新しいIDでのretryへ変換してはいけません。

rollbackが戻せるのは、同じtransaction内の未commitの変更です。外部serviceへ送ったrequest、配信済みevent、observerが見た結果は一般に消せません。event発行意図はoutboxへ置き、必要な取消しは意味を持つcompensationとして設計します。

### Security、capacity、migrationを同じ境界で見る

SSRF防御ではURL文字列を許可するだけでなく、DNSで得たaddress、実connect peer、redirect先をpolicyへ結び付けます。deadlineとcancelはtask停止だけでなく、socket、timer、pool slotがterminal stateへ収束するまでを契約にします。queueやretry budgetは一つのrequestの便利さよりsystem全体のcapacityを守ります。

migrationはexpand、bounded backfill、semantic verify、contract、cleanupへ分けます。old/new reader/writerの共存、stable cursor、new write preservation、verification artifact、restore evidenceがcontract gateです。missing count 0やbuild成功だけをsemantic completionとは呼びません。

### Evidenceの強さを表示する

current Remlのevidenceも同じ原則で読みます。public check/test、public MIR run、native fixed loopback、runtime owner、experimental migration laneは異なる契約を証明します。本巻では6本のrunnable、2本のcheck-only、7本のoperation単位runtime-fail、4本のcompile-failを使い、この差を隠していません。

sourceにsymbolがあること、型検査を通ること、固定helperで動くこと、public runtimeで任意inputを処理できることは別のevidence levelです。各claimへsource、target、command、value/error/resource oracle、非保証を対応させてください。実装が進んだときは同じfixtureと昇格条件で再検証し、証明できた保証だけを広げます。

最後に、外部境界をreviewするときの短い順序を残します。

1. protocolとeffect scopeを一文で定義する
2. phase/state/identityを図または表にする
3. positive、negative、crash/timeout caseを置く
4. final value、storage、resourceをoracleにする
5. evidenceのtargetと非保証を表示する

この順序を守れば、「たぶん届いた」「timeoutだから失敗」「testが一つ通った」といった推測を、再現できる契約と証拠へ置き換えられます。

## 付録B Wire Contract Review

wire contractはfield一覧だけでは完成しません。bytesの境界、decoder state、deadline、failure後のeffect、運用上の上限、review evidenceまでを参加者が共有して初めて、相互運用できるprotocolになります。

この付録では一つのexample contractを、byte、state、time、failure、operation、artifactの六面からreviewします。各質問には回答だけでなく、owner、positive/negative fixture、value/error/resource oracleを対応させてください。未決定項目はdefaultで埋めず、open questionとdecision期限を明示します。

### B.1 Example contract

`SessionUpload v1`を例にreviewします。最初のdraftは次のcontractです。

| 面 | Draft |
| --- | --- |
| request | `version=1`、`kind=session.upload`、`operation_id`、timestamp、schema version、payload bytes、checksum |
| HTTP | `POST /v1/sessions`、`Content-Type`、`Content-Length`、`Idempotency-Key` |
| new success | 201とreceipt |
| duplicate completed | 200と同じreceipt |
| in progress | 202とstatus URL |
| client/schema failure | 400/422 |
| identity conflict | 409 |
| overload | 429または503 |

これは出発点であり、まだinteroperableなcontractではありません。各fieldとoutcomeへ次のdecisionを追加します。

**Identity**: `operation_id`はclientが生成するopaque valueとし、tenant/caller scope内で一意にします。`Idempotency-Key`と同じ値を使う場合も、transport headerとdomain operation identityの責務を別に記述します。canonical payload fingerprintを保存し、同じID・異なるpayloadは409 `IdempotencyConflict`です。

**Time**: timestampはRFC3339文字列だけでなく、timezone、fraction precision、許容clock skew、serverが参照するclockを決めます。timestampはoperation identityの代わりにしません。期限判定にはserver receive timeまたは明示deadlineを使い、client wall clockだけに依存しません。

**Payload**: schema versionごとにpayload field、required/default、unknown-field policy、numeric range、unitを定義します。最大envelope/body/payload sizeを別々に置き、上限超過はallocation前に拒否します。payload bytesをJSON stringへ入れるならbase64 variantとpadding規則も決めます。

**Checksum**: algorithm名、version、対象となるcanonical bytes、encoding前後のどちらで計算するかを固定します。checksumは転送破損検知でありauthenticationではありません。securityが必要なら署名/MACとkey ownershipを別のcontractにします。

**Receipt**: receiptにはoperation ID、server result ID、accepted schema version、commit time、result digestを持たせます。201とduplicate 200でstatus codeは異なってもreceipt本体は同じです。clientはreceipt schemaをvalidationしてからlocal stateをConfirmedにします。

**In progress**: 202ではpoll URLだけでなく、operation identity、`Retry-After`候補、polling expiryを返します。clientは元のoverall deadlineとbudgetを引き継ぎます。202が永続する場合のterminal timeoutとmanual reconciliation ownerも決めます。

**Overload**: 429はcaller/tenant quota、503はservice availabilityとして区別します。ただしどちらも無条件retryではありません。server hint、deadline、attempt/global budget、idempotencyをpure retry decisionへ入力します。

**Retention**: idempotency recordとreceiptの保持期間は最大client retry/recovery windowより長くします。expiry後に同じIDをnew operationとして受けるか、tombstoneで拒否するかを明記します。

review後のartifactは、schema、status decision table、state diagram、canonicalization vector、old/new version matrix、failure timeline、retention policyです。未決定項目にはownerとdecision期限を付けます。「JSON fieldが揃った」でreviewを終えず、各decisionをpositive/negative interoperability fixtureへ変換します。

最低限のfixtureにはnew success、same ID/same payload、same ID/different payload、unknown version/kind、oversize、bad checksum、202→Completed、429/503 hint、response lossを置きます。oracleはHTTPだけでなくreceipt、business row、operation record、outbox、resource cleanupです。

### B.2 Byte-level questions

byte-level reviewでは、同じsemantic valueからsenderとreceiverが同じbytesまたは同じ検証結果に到達できるかを確認します。質問を次の五つのグループに分けます。

**Text encoding**

- JSON text: UTF-8限定か、別encodingも認めるか
- BOM: 許可、無視、拒否のいずれか
- invalid UTF-8や不正escape: 拒否するerror stage
- Unicode normalization: 実施有無と形式

入力を正規化する場合、operation fingerprintやchecksumを計算する前後のどちらで行うかを固定します。見た目が同じ文字列でもcode point列が異なるcaseをgolden vectorに入れます。

**JSON structure**

- duplicate key: 拒否するか、first/last winsを認めるか
- unknown field、missing、`null`、空値: それぞれの意味
- object key order: semanticな意味の有無
- nesting depth、field count、string length: 各上限

duplicate keyの解釈がlibraryごとに異なると、validatorとconsumerが別のvalueを見る危険があります。security境界ではparse時に拒否する方針を明示します。

**Numbers and units**

- integer/decimal: rangeとprecision
- exponent表記、negative zero、leading zero: 許可方針
- ID: numberとstringの選択基準
- 値: 秒、millisecond、byteなどのunit

JSON numberとしてparseできることを、domain range内である証拠にはしません。language間でexactに往復できない値には、string/decimal representationなど別の表現を選びます。

**Payload and checksum**

checksum対象を「payload fieldをbase64 decodeしたbytes」のように一意に記述します。base64 text、decoded bytes、envelope全体では結果が異なります。algorithm、version、padding、canonicalizationに加え、checksum field自身を対象から除くかどうかも決めます。checksum mismatchはauthentication failureとは分けます。

**HTTP framing**

`Content-Length`、transfer framing、実body lengthの不一致はtransport/body stageで拒否します。短いbodyは`TruncatedBody`とし、上限超過は全量buffering前に`BodyTooLarge`とします。trailing bytesを次のresponseとして解釈できないconnectionは破棄します。

canonical encodingを採る場合は、whitespace、escape、Unicode、number表記、key orderをversioned specificationに固定します。ただし、implementationの通常の`stringify` outputを誤って仕様に昇格させません。別のlanguageのserializerでも一致する明示的なalgorithmが必要です。

artifactにはsemantic value、canonical bytes、hash/checksum、expected decode value/errorを持つgolden vectorを置きます。positiveだけでなく、BOM、duplicate key、invalid UTF-8、number境界、異なるnormalization、短いbody、oversizeも含めます。sender/receiverの双方が同じvectorを独立して通ることがexit conditionです。

### B.3 State-level questions

state-level reviewでは、requestを受けた瞬間だけでなく、duplicate、crash、expiry、repairを含む全transitionを確認します。`SessionUpload`のserver stateを次のようにします。

- `Absent`
- `InProgress { owner, lease_until, version }`
- `Completed { receipt, fingerprint }`
- `Rejected { reason, retry_policy }`
- `Expired { tombstone_until }`

主なtransitionは次のとおりです。

| 現在state / input | guard | 次state / response |
| --- | --- | --- |
| Absent / valid request | conditional insert成功 | InProgress / accepted |
| Absent / invalid request | validation failure | Rejectedまたはrecordなし / 4xx |
| InProgress / same fingerprint | lease有効 | state不変 / 202 status |
| InProgress / different fingerprint | 常に | state不変 / 409 Conflict |
| InProgress / recovery | lease切れ、CAS成功 | new ownerのInProgress |
| Completed / same fingerprint | 常に | state不変 / receipt replay |
| Completed / different fingerprint | 常に | state不変 / 409 Conflict |
| Rejected / same request | reason policy | 再検証または同じreject |
| Expired / request | retention policy | reject、またはrisk付きnew operation |

AbsentからInProgressを作るownerはunique constraintまたはconditional insertで一つにします。check-then-insertでは、同時requestによって二つのownerが作られる可能性があります。takeoverもlease時刻だけでなく、観測したowner/versionを条件にしたcompare-and-swapにします。

Rejectedは一種類にまとめません。schema/version/securityのpermanent reasonは、同じkeyでretryしても変わりません。temporary dependency failureならInProgressのままrecoveryするか、明示的なretryable rejectにします。どちらを選ぶかでclient actionとretentionが変わります。

Expired keyの再利用は危険です。server recordを削除しても、business effectやclientの古いretryが残る可能性があります。再利用を許すなら、最大retry window、tombstone、business operation IDの保持期間を揃え、重複riskをprotocolに明記します。安全性を優先する場合はkeyを再利用不可にします。

state machineにはrepair transitionも必要です。

- worker crash、business write前: lease takeoverして再開
- business commit済み、recordだけInProgress: reconcilerがoperation ID/outboxを照合してCompletedへ遷移
- Completedだがreceipt blob欠落: businessを再実行せず、結果参照からreceiptを再構築
- local response loss: state不変のままreceipt replay

reconcilerは期限indexとbounded batchを使い、repair前後のversionをauditへ残します。repairが推測に依存する場合は自動遷移せずmanual queueへ送ります。

artifactはstate diagram、transition table、invariant表、concurrency/crash fixtureです。invariantには、active ownerは1つ、Completedならbusiness row/outbox/receiptが整合、Conflictならstate/effectが不変であることを置きます。全transitionでpublic responseとresource cleanupが一意に決まることがexit conditionです。

### B.4 Time-level questions

time-level reviewでは、すべての「30秒」を同じ期限とみなしません。`SessionUpload`には少なくとも次の時間があります。

| 時間 | owner | 目的 | 超過時 |
| --- | --- | --- | --- |
| client overall deadline | client | callerが待つ全体予算 | local timeout、remoteはunknownの可能性 |
| attempt timeout | client transport | 一回のconnect/send/read上限 | retry decisionへ戻る |
| server processing deadline | server | workerとdependencyの処理上限 | cancel要求、state回収 |
| lease duration | operation store | single ownerの生存期間 | CAS takeover候補 |
| poll interval/expiry | protocol | 202 status照会 | stopまたはmanual reconciliation |
| idempotency retention | server | duplicate replay/conflict | tombstoneまたは再利用policy |
| audit retention | operator | 調査・compliance | storage policy |

clientが30秒で待つのをやめても、serverが29秒でcommitし、responseだけ遅れることがあります。client deadlineはremote deadlineではありません。clientはoperationをUnconfirmedにし、同じidentityで照会します。

server processing deadlineも「effectなし」を意味しません。dependency送信後やdatabase commit応答待ちで期限が来た場合はresult unknownです。workerへcancelを通知しつつ、operation stateをUnknown/InProgress recovery laneへ残します。commitの有無が確定するまでnew ownerがblindにbusiness writeを繰り返さないようにします。

elapsed timeoutの測定にはmonotonic clockを使います。wall clockはNTP補正や手動変更で前後するため、sleep/deadline差分には不向きです。wall-clock timestampはaudit、protocol timestamp、expiryの永続表現に使い、clock sourceとprecisionを明記します。

distributed clock skewを受け入れる場合は、server receive timeを基準に許容windowを判定します。windowを広げるほど古いrequestのreplay riskが増えるため、nonce、operation ID、idempotency record、署名timestampを組み合わせます。timestamp単独では重複を防ぎません。

idempotency retentionは最大client retry window、offline recovery、response-loss検知時間より長くします。expiry後にrecordだけ消すと、古いretryがnew operationになります。tombstone期間とbusiness operation IDの保持期間も合わせます。

retry delay、server hint、poll intervalは残りのoverall deadlineを超えてはいけません。global retry budgetも時間とattemptの両方を消費します。新しいattemptごとにdeadlineをリセットしません。

fixtureにはdeadline直前、hintが期限後、wall clock backward/forward、lease境界、retention直前/直後を置きます。fake monotonic/wall clockを分けて用意し、oracleはaction、state、attempt count、expiry判定、resource cleanupとします。

### B.5 Failure-level questions

failure-level reviewでは、低層のerrorをstableなpublic categoryへ対応付け、operation stateと次のactionを一意に定めます。`SessionUpload`では次の分類を出発点にします。

| Category | 例 | operation state | client action |
| --- | --- | --- | --- |
| transport | refused、truncated response | 未送信ならAbsent、送信後はunknown | retry decision / inquiry |
| protocol | malformed HTTP、frame不正 | server stateを別途確認 | connection破棄 |
| encoding | invalid UTF-8/base64 | Rejected | 修正してnew request |
| schema/version | required欠落、unsupported version | Rejected | contract修正 |
| authorization/security | capability不足、SSRF拒否 | Rejected | retryしない |
| business conflict | same key/different payload、domain競合 | Completed/Rejected不変 | caller解決 |
| temporary overload | 429/503、capacity | Absent/InProgress | budget内で待機 |
| internal | storage/runtime failure | phase依存 | recovery/inquiry |
| result unknown | commit応答loss、response loss | InProgress/Completed | same identityで照会 |

分類順もcontractです。invalid bytesをdomain errorとして扱ったり、unsupported versionを500へ対応付けたりすると、clientが誤った修正やretryを選びます。最初に該当する境界で停止し、後段のerrorを返しません。

external responseにはstable code、safe message、operation/audit ID、retry hintだけを置きます。raw URL、credential、SQL、stack trace、payloadを含めません。internal diagnosticはcause chain、stage、owner、sanitized context、audit IDを持ち、external codeと相互参照できるようにします。

server internal failure時のoperation stateはphaseで決めます。business write前で再開可能ならlease付きのInProgressを残します。永久的なdomain rejectではRejectedとresponseを保存し、same key/same fingerprintに対して同じrejectをreplayします。business commit済みの可能性があるならresult unknownとして扱い、500 Rejectedへ潰しません。reconcilerがoperation ID、business row、outboxを照合します。

500やtransport errorを一律retryすると、二重effect、永久loop、retry stormが起きます。retry decisionはphase、identity、deadline、attempt/global budget、server hintを入力にします。security、schema、conflictはretry候補から外します。

failure fixtureは各categoryの代表と境界caseを持ちます。特にmalformed envelopeとdomain violation、before/after-send timeout、commit前後のstorage failure、same ID/different payload、429/503 hintを分けます。oracleはpublic code、operation state、business row、retry action、sanitized audit、resource cleanupです。

reviewのexit conditionは、すべての低層のfailureがstable category、state transition、external response、internal diagnostic、client actionへ対応し、unknownを誤ってFailedへ縮退させていないことです。

### B.6 Operational questions

operational reviewでは、protocolが正常に動く条件だけでなく、capacity、deployment、observability、recoveryのownerを確認します。

**Capacity**

| Resource | Limit例 | 超過時 | owner |
| --- | --- | --- | --- |
| request rate | tenant/global req/s | 429 + safe hint | admission policy |
| envelope/body | byte上限 | 413/`BodyTooLarge` | HTTP decoder |
| in-flight operations | tenant/global count | 429/503 | operation scheduler |
| idempotency rows | retention + quota | admission停止/cleanup | operation store |
| outbox rows | backlog/age上限 | write backpressure | publisher |
| connections | pool/listener上限 | wait/refuse | transport adapter |

上限は単一requestの値だけでなく、tenantとglobalの両方を持たせます。超過時のstatusとstable code、および`Retry-After`が候補か命令かを固定します。queueへ入れた後にdeadlineを使い切らないよう、admission時に残りbudgetも確認します。

**Observability**

metricsはoutcome、phase、attempt bucket、version、capacity reasonなどの低cardinalityなlabelを使います。operation ID、URL、user ID、raw errorはmetric labelへ入れず、trace/logへ置きます。必要なmetricにはin-flight、queue wait、operation state count、duplicate/conflict、outbox age、retry/stop reason、resource cleanup failureがあります。

logにはoperation ID、fingerprint digest、state transition、attempt、peer category、audit IDを残します。secret header、payload、credential付きURLはredactします。traceがsampleされなくてもsecurity/conflict auditが失われないよう、別のsinkを決めます。

**Rolling deployment**

v1 serverとv2 client、v2 serverとv1 clientのcompatibility matrixを作ります。supported versionをhealth/capability endpointで公開するか、`UnsupportedVersion` responseからnegotiationするかを決めます。negotiation failure時はpayload decoderへ進む前に停止します。

feature flagでwire meaningを変更すると、同じversion・同じbytesが時期やinstanceで別の意味になります。wire-visibleな差はversion/fieldで宣言し、flagはdeployment admissionに使います。mixed fleetでも同じcontractを返すまでtrafficを広げません。

**Recovery and maintenance**

idempotency expiry、outbox retry、stuck InProgress、dead-letter、reconciliationのrunbookを用意します。cleanup jobはbounded batchとrate limitを持ち、active retry window内のrecordを削除しません。backup/restore後もoperation stateとbusiness rowの対応を検証します。

**Operational test**

load/soakではthroughputだけでなく、queue wait、deadline miss、retry amplification、pool reuse、outbox lag、shutdown drainを測ります。rolling upgrade testにはold/new matrix、flag切替、rollback、mixed instanceを含めます。failure drillではstore unavailable、publisher停止、clock skew、capacity exhaustionを注入します。

exit conditionは、各limitとalertにowner、threshold、public outcome、runbook、recovery testがあり、metric cardinalityとsecret handlingがreview済みであることです。

### B.7 Review artifacts

wire contract reviewの最終成果物はschema file一つではありません。各判断を別のartifactへ分け、相互参照できるreview packetにします。

| Artifact | 主な内容 | 最低oracle |
| --- | --- | --- |
| protocol/schema | field、type、required、version、size | positive/negative payload |
| canonicalization spec | encoding、order、normalization、checksum対象 | golden bytes/hash |
| state transition table | duplicate、lease、expiry、repair | state/effect invariant |
| error/status table | category、HTTP、state、client action | stable code/action |
| compatibility matrix | old/new producer/consumer/server/client | expected value/error |
| threat model | authority、SSRF、replay、secret、abuse | rejected peer/request |
| capacity table | tenant/global limit、backpressure | public outcome/resource |
| failure timeline | send/commit/response/shutdown位置 | final storage/resource |
| example trace | operation IDによる正常・失敗時間線 | event順序 |
| version/retention policy | negotiation、deprecation、expiry | gate/owner/date |
| runbook | stuck state、outbox lag、restore、incident | recovery drill |

各artifactにはowner、status、source of truth、version、last verified implementation/target、実行command、verification dateを持たせます。単なる文書更新日ではなく、どのimplementationに対して検証したかが必要です。生成物ならgenerator sourceとhashも記録します。

artifact間の不変条件もreviewします。schemaのversionとcompatibility matrix、state tableとerror response、capacity limitとmetric/alert、retentionとcleanup runbookが一致しなければなりません。一方だけを更新したchangeはdriftとしてgateを失敗させます。

Reml source exampleはcontractの一投影です。frontend checkが通ることは型/構文surface、public MIR runはexecutor接続、native fixed loopbackは指定targetのsocket lifecycleを証明します。別language consumerがgolden vectorを読めること、production migrationが安全であることは別gateです。一つのgreen checkを他gateへ転用しません。

review gateを次のように分けます。

1. schema/registry source review
2. canonical vectorのlanguage間一致
3. positive/negative public execution
4. loopback/failure resource lifecycle
5. compatibility/mixed-version test
6. capacity/security/recovery drill
7. migration/rollout judgment

実装がまだcheck-onlyなら、そのgateを`check-only pass`と表示し、runtime/production欄はpendingまたはdeferredのままにします。deferredにはowner、理由、再開条件を付けます。

release前のexit conditionは、必須artifactが揃い、open questionがdecisionまたは明示的なdeferredになり、各claimに直接のevidenceと非保証があり、drift checkがpassしていることです。review packet自体のsnapshot/hashをrelease artifactへ残し、後から同じcontractを再現できるようにします。

## 付録C 実装前の思考実験

codeを書く前に、設計が最も困る事態を一つずつ固定して考えます。この付録の6つのscenarioは、重複処理、永久待機、旧consumer、capacity exhaustion、secret漏洩、target driftです。

各思考実験では「何が起きるか」だけでなく、守るinvariant、最初に破綻する暗黙の仮定、観測できるstate、安全な次のaction、必要なfixtureを記録してください。答えが「運用で注意する」だけならcontractは未完成です。owner、limit、error、recovery、exit conditionまで設計へ戻します。

### C.1 Peerが二度処理する

同じrequestが二回完全に届き、二つのworkerがほぼ同時に処理を始めたと仮定します。最初に「一回分へ収束させるeffect scope」を列挙します。database rowだけでなく、email、audit event、billing、cache invalidation、metric、外部APIを含めます。

守るinvariantは次のように具体化します。

- business rowは一件
- idempotency ownerは一つ
- same key/same fingerprintは同じreceipt
- same key/different fingerprintはconflictで副作用0
- outbox event IDは一つ
- email/billingなど非可逆effectは一回分

request受理時は`(caller_scope, key)`のunique constraintまたはconditional insertでsingle ownerを確立します。check-then-actでは二つのworkerが同時にAbsentを観測しえます。loserは新しい処理を始めず、InProgressへjoinするかCompleted receiptをreplayします。

business row、Completed record、outbox rowは同じtransactionへ置きます。publisherがoutboxを二回送る可能性に備え、同じevent IDを使用し、consumerもそのIDでdeduplicateします。email providerやbilling APIにも可能ならoperation IDを渡し、local outboxだけにexactly-onceを期待しません。

effectごとにscopeと保持期間が違います。cache invalidationは重複しても許容できる場合がありますが、billingは許容できません。metric incrementはbusiness exactly-onceの対象外にしてduplicate metricを別に数える選択もあります。何を一回にするかを明示します。

concurrency fixtureはbarrierで二つのrequestを同時にconditional insertへ進めます。さらにowner crash、publisher duplicate、consumer再起動、同key異payloadの条件を加えます。oracleはowner数、business row、receipt、outbox/event delivery、billing/email call countです。

この思考実験で二重effectが見つかったら、retryを禁止するだけで終えません。identityを最初のdurable boundaryへ運び、各external effectのdedup ownerとrecovery pathを設計へ追加します。

### C.2 Responseが永久に来ない

request bytesは送信済みで、serverからresponseが永久に届かないと仮定します。callerの待機は有限にしなければなりませんが、deadline到達をremote failureへ変換してはいけません。守るinvariantは「待機resourceを解放しつつ、operation identityとunknown stateを失わない」です。

deadline到達時はinner requestへcancelを通知し、reader/writer task、timer、socket、pool slotをterminal stateへ収束させます。途中のconnectionは再利用しません。ただしsocket closeはserver effectを取り消しません。local operation recordは`Unconfirmed { operation_id, fingerprint, last_phase }`としてdurableに残します。

user-facing outcomeも`Failed`ではなく「処理状態を確認中」「結果を取得できませんでした」のように区別します。二重送信を誘発するnew operation buttonを安易に出さず、same identityの再確認actionを用意します。

protocolにstatus inquiryがあれば、overall recovery deadlineとbudget内でpollします。Completedならreceiptを保存し、InProgressならhintを考慮して待ち、Absentなら送信phaseとretention policyから再送可否を決めます。poll自体がtimeoutしてもUnconfirmedを維持します。

status inquiryがないprotocolではmanual reconciliation routeが必要です。operatorはoperation ID、送信時刻、target、fingerprint digest、downstream audit IDから結果を照合します。結果を確認できない場合のcompensationまたはuser通知policyも決めます。

fixtureはserver commit後にresponseを永久dropし、fake clockでcaller deadlineを進めます。oracleはclient Unconfirmed、server Completed、business row 1、open resource 0です。recovery pollまたはmanual reconciliation後にConfirmedへ遷移し、business rowが増えないことを確認します。

この思考実験でoperation IDを再起動後に失う設計なら、network retryより先にlocal durable outboxを追加する必要があります。

### C.3 Old readerが残る

schemaから旧fieldやfallbackを削除する直前に、旧binaryが一台だけ残っていると仮定します。その一台がbatch worker、drain中instance、offline client、rollback imageのどれでも、新dataを読めなければmigrationは未完了です。

守るinvariantは、compatibility window中にold/new readerとwriterの全組合せが定義済みであることです。

| Reader / Writer | old writer | new dual writer | new-only writer |
| --- | --- | --- | --- |
| old reader | pass | passが必要 | 非互換。旧版の読み手を停止してから書き手を切り替える |
| new fallback reader | pass | pass | pass |
| new-only reader | 非互換。旧版の書き手を停止し、欠損値の補完を確認してから読み手を切り替える | pass | pass |

expandではnullable new fieldとfallback readerを先にdeployし、new writerは旧/new両表面をdual-writeします。backfillとsemantic verifyを終えても、old writer/readerが0である証拠がなければcontractへ進みません。

「0台」の証拠はdeployment dashboard一つに依存しません。inventory、version heartbeat、read/write metrics、queue consumer、scheduled job、offline client policyを照合します。metric labelはversionの低cardinality値を使い、観測windowは最大job/client間隔より長くします。

old field削除後に旧binaryへrollbackすると、new-only dataを読めない可能性があります。release planにはrollback可能点をphaseごとに記録し、contract後は旧binary rollbackではなくnew readerのforward-fixを優先します。cleanupはrequired constraint追加とも別releaseにします。

fixtureはold reader/new writer、new reader/old data、deployment inventory上の幽霊instance、metric遅延、rollback imageを含めます。oracleはdomain value、field preservation、version count、contract gate、rollback/forward-fix actionです。

この思考実験で「たぶん全台更新済み」しか答えられない場合、contract phaseを延期し、compatibility windowとversion evidenceを設計へ追加します。

### C.4 Queueが満杯になる

downstream networkが遅くなり、memory queue、persistent outbox、connection poolがhard limitへ達したと仮定します。守るinvariantは「bounded resourceを超えず、受理したoperationのdurabilityを黙って失わない」です。

入口ではadmissionを明示します。queueへ入れられないrequestを一度acceptedとしてから捨てるのではなく、429/503やlocal retain outcomeを返します。caller/tenant quotaとglobal capacityを分け、retry hintはoverall deadlineとbudget内でのみ使える候補値にします。

memoryへ無制限に積むと、network障害がprocess OOMへ拡大します。queue capacity、item/byte上限、最大waitを持たせます。wait中にもdeadlineを消費するため、残り時間が処理見積りを下回るrequestは早めにrejectします。

persistent outboxが満杯の場合、古いUnconfirmedや未配信eventを勝手に削除して空きを作りません。new admissionを停止し、high-severity alert、runbook、manual drainを起動します。retention cleanupはconfirmed/expiredかつretry window外のrecordだけをbounded batchで処理します。

priority queueを使うなら、high priorityの定義とquotaを固定します。highが継続するとlowが永久に処理されないstarvationが起きるため、age promotion、reserved capacity、最大待機時間を設けます。priorityをuser入力のまま信頼しません。

backpressureはpublisherだけでなくrequest入口へ伝播させます。outbox lag、oldest age、queue items/bytes、in-flight、reject reason、drain rateをmetricにします。operation IDをlabelには入れません。

fixtureはconsumer停止、slow network、disk quota到達、priority flood、shutdown中full queueを作ります。oracleはmemory/disk上限内、accepted item loss 0、明示reject数、starvation上限、alert発火、recovery後のdrain、open task/connection 0です。

この思考実験で「diskが増えるまで待つ」しか答えられない場合、admission、durability class、capacity owner、runbookを設計へ追加します。

### C.5 Secretがerrorに入る

malformed URL、header、payloadをerror messageへそのまま埋め込んだと仮定します。credential付きuserinfo、query token、`Authorization`、cookie、署名、personal payload fragmentがlog、trace、metric label、alert、client responseへ複製される可能性があります。

守るinvariantは「diagnosticがfailureを特定できても、secret valueを再構築できない」です。入力を文字列化してから正規表現で消すのではなく、structured valueの段階でfield classificationとredactionを行います。

| Field | external response | internal log/trace | metric |
| --- | --- | --- | --- |
| operation/audit ID | 許可 | 許可 | label不可 |
| canonical host | policyにより許可 | 許可 | bounded categoryのみ |
| path/query | safe pathのみ | query削除/分類 | 不可 |
| authorization/cookie | 不可 | hashも原則不要 | 不可 |
| payload | 不可 | schema/error位置のみ | 不可 |
| peer address | category化 | access policy付き | address classのみ |

error typeはstage、stable code、safe field name、expected/actual category、audit IDを持ちます。raw value、full URL、SQL、stack traceはexternal responseへ出しません。cause chainも各層でsanitized contextだけを追加します。

production defaultでraw request/response dumpを有効にしません。incident用debug captureが必要なら、明示approval、対象operation/時間範囲、byte上限、暗号化、access audit、retention expiry、自動削除を持たせます。capture失敗時に通常logへfallbackしません。

redaction testにはuserinfo URL、query token、mixed-case secret header、cookie、invalid UTF-8、nested payload、cause chain、alert templateを置きます。known secret markerが全sinkに存在しないことをscanし、同時にstable code、stage、audit IDが残ることをassertします。metric cardinalityも検査します。

第三者libraryのerrorがraw inputを含む場合はboundaryでwrapし、safe categoryだけを保持します。この思考実験で調査にraw dumpが必須なら、error modelとobservability fieldが不足しているため、構造化diagnosticを設計へ追加します。

### C.6 Targetが変わる

native loopbackで成立した設計をWASIやbrowser targetへ移すと仮定します。protocolの意味を変えなくても、利用できるcapabilityとevidenceが変わります。

| Surface | native | WASI例 | browser例 |
| --- | --- | --- | --- |
| raw TCP/UDP | host socket | runtime capability依存 | 原則直接不可 |
| DNS/connect peer | resolver/socketで制御 | host実装依存 | browser/network stack管理 |
| TLS | client/runtime owner | host/runtime依存 | browserが終端 |
| monotonic clock | runtime clock | API capability依存 | performance clock等 |
| durable outbox | filesystem/database | preopen/storage依存 | IndexedDB等 |
| cancel/stream | task/socket | runtime API依存 | fetch/AbortSignal等 |

守るinvariantは、target固有APIが変わってもprotocol state、failure category、idempotency、retry decision、domain resultの意味を保つことです。portable pure coreには次を残します。

- schema/version validation
- canonical fingerprint/checksum decision
- operation/state transition
- retry action table
- domain ruleとreceipt construction

transport、clock、random、storage、TLS、DNS、audit sinkはcapability interfaceを介し、target別adapterへ分けます。interfaceは便利な最小公倍数ではなく、contractが必要とするoperationとfailureを表します。browserでconnect peerを直接検証できないなら、同じSSRF claimを掲げず、trusted backendへauthorityを移します。

evidenceもtargetごとに分けます。native fixed loopback passからWASI/browser runtime supportを推論しません。各targetでbuild/check、public execution、positive/negative fixture、resource lifecycleを取り直します。利用不能なraw socket caseはunsupportedとしてstable errorまたはcompile-time capability failureを示します。

durable outboxのatomicityやretentionもstorage adapterによって変わります。filesystem rename、database transaction、browser storage transactionの保証をmatrixにし、同じrecovery algorithmが成立するか確認します。clock precisionやbackground suspensionはdeadline/pollingへ影響します。

V14でこの境界を再検証するときは、target capability matrix、same-source fixture、differential value/error oracle、deferred ownerを用意します。sourceが同じでもtarget artifactと実行commandを別evidenceとして残します。

これら六つの思考実験へ明確な答えがなければ、happy-path implementationを始めても後からcontractが崩れます。最初からすべてを予測する必要はありません。ただしunknownを暗黙defaultにせず、台帳へowner、decision期限、failure fixture、再開条件として残してください。

実装開始のexit conditionは、各scenarioのinvariant、危険なtimeline、暫定decision、検証方法が明記され、未決定項目が可視化されていることです。これによりunknownを抱えたままでも、保証を誇張せず安全に実装を進められます。
