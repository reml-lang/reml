# `std.crypto` / `std.identity` / `std.random`

本章では、digest、UUID、乱数の公開 API と、それらが扱う型・所有権を定める。対象と名前空間は[適用範囲](#1-適用範囲)、型と所有権は[公開型](#2-公開型)を参照する。乱数では、再現可能な操作と OS からエントロピーを得る操作が別の公開入口にある。

## 1. 適用範囲

本章は、移植的な暗号学的 digest、UUID の表現、決定的疑似乱数、OS entropy を使う UUID の生成と secure random の正準公開面を定義する。各名前空間の役割は次のとおりである。

| 正準名前空間 | 扱う操作 | 詳細 |
| --- | --- | --- |
| `std.crypto.digest` | one-shot / streaming digest、parse / format、constant-time 比較 | §3 |
| `std.identity.uuid` | UUID の表現・変換 | §4・§5 |
| `std.random` | 明示的な `Rng` owner を更新する決定的疑似乱数、sampling、state 操作 | §6・§7 |
| `std.random.secure` | 決定的 `Rng` を使わず、OS entropy から生成する bytes・token | §8 |
| `std.random.uuid` | OS entropy と時刻を使う UUID の生成 | §5 |

鍵生成・署名・暗号化、一般用途の非暗号学的 hash は別の実装単位（slice）で定義する。本章の API へ暗黙に混在させない。

## 2. 公開型

宣言する型は、次の役割に分かれる。型の構成要素は、続く宣言を正本とする。

| 役割 | 型 |
| --- | --- |
| digest の値・選択肢・失敗 | `DigestAlgorithm`、`DigestEncoding`、`SecretBytes`、`Digest`、`CryptoError` |
| UUID の表現と変換の失敗（`std.identity.uuid`） | `UuidStyle`、`UuidError` |
| UUID の生成と entropy の失敗（`std.random`） | `EntropyError`、`IdentityError` |
| 決定的乱数・sampling・secure token の選択肢と失敗 | `RangeError`、`SampleError`、`TokenAlphabet`、`RandomAlgorithm` |
| 内部表現を公開しない owner | `Hasher`、`Rng`、`SecretText` |

```reml
pub enum DigestAlgorithm {
  Sha256,
  Sha512,
}

pub enum DigestEncoding {
  Hex,
}

pub type SecretBytes = bytes

pub record Digest {
  algorithm: DigestAlgorithm,
  bytes: bytes,
}

pub enum CryptoError {
  UnsupportedAlgorithm(string),
  InvalidLength(uint, uint),
  InvalidEncoding(string),
  InputTooLarge(uint),
  Finalized,
  Internal(string),
}

pub opaque Hasher

pub enum UuidStyle {
  Hyphenated,
  Simple,
}

pub enum UuidError {
  InvalidLength(int),
  InvalidEncoding(string),
  InvalidVariant,
  InvalidVersion(int),
}

pub enum EntropyError {
  Unavailable(string),
  Internal(string),
}

pub enum IdentityError {
  Entropy(string),
  ClockUnavailable(string),
  InvalidTimestamp(int),
  Internal(string),
}

pub opaque Rng

pub enum RangeError {
  Empty,
  Reversed,
  Overflow,
}

pub enum SampleError {
  CountExceedsLength(int, int),
  RngUnavailable,
  AllocationFailed(string),
}

pub enum TokenAlphabet {
  UrlSafe,
  Alphanumeric,
  HexLower,
}

pub opaque SecretText

pub enum RandomAlgorithm {
  Stable,
}
```

`Uuid` は、[std.errors の公開型](../errors/reference.md)で定義済みの `std.errors.diagnostic.Uuid` と、String-backed な意味 alias を共有する。`std.identity` に同名の別表現や、未検証の暗黙変換を新設しない。

**`Hasher` の一意所有と終端。** `Hasher` は copy 不能な一意 owner である。

| 操作・状態 | 所有権と失敗の扱い |
| --- | --- |
| `update` | mutable borrow を受け、owner を返さない。 |
| `finish` | owner を消費（consume）する。 |
| finish 後の利用、二重 finish、foreign / stale handle | `CryptoError.Finalized` 相当で fail closed にする。 |
| 未使用 owner の scope 終了 | 一度だけ解放する。 |

**`Rng` の一意所有と状態更新。** `Rng` も copy 不能な一意 owner である。明示 seed を受け取って正規 owner を生成する入口は `seeded` だけとし、暗黙の global RNG や未宣言の constructor を追加しない。子 owner を作る `split` の規則は§7に従う。

`float`、`int`、`next_u64`、`sample`、`shuffle`、`split` は、mutable borrow 中だけ状態を前進させる。stale / foreign handle を、zero 値を返す有効な乱数源として扱わない。

**`SecretText` の構築と共有所有。** `SecretText` は、通常の `string` や official package 固有の同名型とは別の opaque typed-ARC carrier である。

| 対象 | 契約 |
| --- | --- |
| 公開 API による構築 | OS entropy から生成した値だけを構築する。通常の文字列からの unchecked constructor を公開しない。 |
| clone | retain する。 |
| drop | last-owner release とする。 |

## 3. Digest API

```reml
fn digest(algorithm: DigestAlgorithm, bytes: bytes) -> Result<Digest, CryptoError>
fn hasher(algorithm: DigestAlgorithm) -> Result<Hasher, CryptoError>
fn update(hasher: &write Hasher, bytes: bytes) -> Result<(), CryptoError> !{write}
fn finish(hasher: Hasher) -> Result<Digest, CryptoError>

fn format(
  digest: Digest,
  encoding: DigestEncoding = DigestEncoding.Hex,
) -> string

fn parse(
  algorithm: DigestAlgorithm,
  text: string,
  encoding: DigestEncoding = DigestEncoding.Hex,
) -> Result<Digest, CryptoError>

fn constant_time_equal(left: SecretBytes, right: SecretBytes) -> bool !{security}
```

`digest` は入力全体を一度に計算し、`hasher`・`update`・`finish` は chunk を順に処理する。`format`・`parse` は text 表現との変換、`constant_time_equal` は secret byte 値の比較を担う。

**計算と入力。** `digest` と `hasher` は、次の2 algorithm を最低実装集合とする。

| algorithm | digest の出力長 |
| --- | --- |
| SHA-256 | 32 byte |
| SHA-512 | 64 byte |

未知の algorithm tag は、推測や fallback で処理せず拒否する。同じ入力に対し、one-shot と streaming は同じ結果を返さなければならない。streaming には、非空・空 chunk からなる任意の列（空の列も含む）を渡せる。

| 対象 | 所有権・上限の契約 |
| --- | --- |
| 入力 byte 列 | 呼出し中だけ借用（borrow）する。 |
| `Digest.bytes` | 入力から独立した owned copy とする。 |
| 入力長 | 単一呼出しと stream の累計入力を有限上限で検査し、上限超過を `InputTooLarge` へ写像する。 |

`update` が失敗した場合、その呼び出しで渡した入力は取り込まれず、呼び出し前の計算状態から続けられる。

部分更新に失敗した場合、owner を不定状態へ進めてはならない。

**text 表現。**

| 操作 | 入出力の規則 |
| --- | --- |
| `format` の Hex | 1 byte を2文字の lowercase ASCII へ変換する。 |
| `parse` | 大文字 hex も入力として受理できる。奇数長、不正文字、algorithm と一致しない decoded length は拒否する。 |

`format(parse(...))` は、lowercase canonical text を返す。

**secret 比較。** `constant_time_equal` は、次の規則を満たす。

- secret byte 値に依存する early return を行わない。
- 長さの相違も最終結果へ畳み込む。
- 共通 prefix の内容や最初の不一致位置を、制御フローで露出しない。

この契約は、OS scheduler や CPU まで含む絶対時間の同一性を保証するものではない。secret は保持・log・diagnostic へ複製しない。

`format` と `parse` を直接呼び出すとき、frontend は省略された `encoding` に `DigestEncoding::Hex` を補う。関数値と provider ABI では全引数を渡す。公開 LLVM AOT で、既定値を省略した入力と明示した入力の出力が一致することを確認した。 F447の照合記録

## 4. UUID format API

```reml
fn format(
  value: Uuid,
  style: UuidStyle = UuidStyle.Hyphenated,
) -> string
```

返す text は lowercase ASCII とし、次の style に従う。

| style | 表記 | 文字数 |
| --- | --- | ---: |
| `Hyphenated` | `8-4-4-4-12` | 36 |
| `Simple` | hyphen なし | 32 |

UUID の128 bit値、version、variant は変更しない。

**入力と失敗。** 既存の `Uuid` 値が lowercase canonical hyphenated text でない場合、provider は推測修復せず fail closed にする。

現行 manifest 署名は非 `Result` である。このため、frontend では生成元を `Uuid` に限定し、ABI 境界の foreign / stale / 不正値は trap へ進めず、stable provider error envelope へ変換する。

直接呼出しで省略された `style` は、frontend が `UuidStyle::Hyphenated` で補う。`parse` で検証した値を渡し、公開 LLVM AOT で省略時と明示時の出力が一致することを確認した。 既定引数の確認

**提供状況（2026-12-02）。** 現行の LLVM AOT provider には非正準入力を正規化する経路と、不正入力に空文字を返す経路がある。公開型の生成元と provider の失敗通知に残る差はF448を参照する。 UUIDの対照

## 5. UUID変換・生成 API

変換は `std.identity.uuid`、生成は `std.random.uuid` にある。変換は値だけを扱い、生成は乱数と時刻を使うため、モジュールを分けている。

```reml
// std.identity.uuid
fn from_bytes(bytes: bytes) -> Result<Uuid, UuidError>
fn parse(text: string) -> Result<Uuid, UuidError>
fn to_bytes(value: Uuid) -> bytes

// std.random.uuid
fn v4() -> Result<Uuid, EntropyError> !{random}
fn v7() -> Result<Uuid, IdentityError> !{random, time}
```

生成した値を文字列にする例を示す。

```reml
use std.identity.uuid as Uuid
use std.random.uuid as RandomUuid

fn main() -> int !{io, random} {
  match RandomUuid.v4() with
  | Ok(id) -> { println(Uuid.format(id)); 0 }
  | Err(_) -> 1
}
```

**変換と受理する値。**

| 対象・操作 | 規則 |
| --- | --- |
| byte 表現 | network byte order の16 byte とする。 |
| `from_bytes`・`parse` | RFC 4122 variant かつ version 4または7だけを受理する。 |
| `parse` の text 入力 | lowercase の `8-4-4-4-12` canonical 表記に限る。大文字、simple 表記、余分な空白を暗黙補正しない。 |
| `to_bytes` | 検証済み `Uuid` の128 bitをそのまま返す。 |

ABI 境界に不正な String-backed 値が渡された場合、非 `Result` 署名の `to_bytes` は空 `bytes` を返して fail closed にする。

**生成。**

| API | entropy・時刻と生成規則 |
| --- | --- |
| `v4` | 決定的 `Rng` を使わず、OS entropy を使う。 |
| `v7` | 呼出時の system wall clock から Unix epoch millisecond を取得して48 bit big-endian へ格納し、残りを OS entropy で満たす。version nibble は7、variant は RFC 4122へ固定する。 |

`v7` は時計が戻った場合も、その呼び出しで観測した時刻を記録する。同じミリ秒内の並びは乱数部分で決まる。取得失敗は `ClockUnavailable`、Unix epochより前または48ビット範囲を超える時刻は `InvalidTimestamp`、OSの乱数取得失敗は `Entropy` を返す。

**署名の補正と将来の境界。** 現行の公開型集合には `WallClock` と `Clock.utc` がなく、frontend も default 引数契約を持たない。このため、candidate の `v7(clock: WallClock = Clock.utc())` は、零引数の system-clock 境界へ明示補正する。

clock を注入できる生成器は将来の別 API であり、この関数へ存在しない型を新設しない。

**実装注記（2026-11-03の静的照合）。** `v4`・`v7` の entropy 取得失敗を公開 `Result` へ渡す経路と、clock / timestamp の失敗情報は F449で照合する。通常入力の生成結果と、失敗時の契約を分けて確認する。

## 6. Deterministic random API

```reml
fn next_u64(rng: &write Rng) -> uint !{write}
fn float(rng: &write Rng) -> float !{write}
fn int(rng: &write Rng, range: Range<int>) -> Result<int, RangeError> !{write}
```

各 API は、明示的に渡された `Rng` の状態を使う。基本の遷移、浮動小数点値、整数の範囲指定を分けて読む。

| API | 状態更新と返値 |
| --- | --- |
| `next_u64` | seed に対して再現可能な SplitMix64 遷移を1回行う。 |
| `float` | 上位53 bit を使い、有限な `[0, 1)` の値を返す。 |
| `int` | 半開区間 `[start, end)` の整数を返す。rejection sampling で剰余 bias を避け、成功値は必ず指定区間内に収める。 |

`int` の拒否条件は次のとおりである。

| 条件 | `RangeError` |
| --- | --- |
| `start == end` | `Empty` |
| `start > end` | `Reversed` |
| 不正な carrier、または表現不能な演算 | `Overflow` |

`int` が `Err` を返した場合、乱数状態は呼び出し前のまま残る。

`float` と `int` は公開 MIR と Darwin arm64 の LLVM AOT で提供する。同じシードと呼び出し順では、返り値と以後の乱数状態が一致する。

**実装注記（2026-11-03の静的照合）。** 選定 provider の range carrier 検査と、ABI の tuple / integer decode から `Overflow` へ渡す経路は F450で照合する。不正 `Rng` の扱いは、§2の一意所有とF445の追補も参照する。

## 7. Sampling・state API

```reml
fn seeded(seed: uint, algorithm: RandomAlgorithm) -> Rng
fn split(rng: &write Rng) -> Rng !{write}
fn sample<T>(rng: &write Rng, values: List<T>, count: int) -> Result<List<T>, SampleError> !{write}
fn weighted_index(rng: &write Rng, weights: &int[]) -> Result<int, WeightError> !{write}
fn shuffle<T>(rng: &write Rng, values: &write Buffer<T>) -> () !{write, panic}
```

**seed と子 owner。** 現行 frontend は default 引数を表現しない。このため、candidate の `algorithm = RandomAlgorithm.Stable` は暗黙に削除せず、明示引数へ補正する。

| 対象 | 再現性・所有権の規則 |
| --- | --- |
| `Stable` | SplitMix64 の固定遷移を選ぶ。同じ seed と同じ呼出列は、同じ結果を返す。 |
| `split` | 親を1回前進させ、その出力を子の seed とする。同じ親履歴からの split は再現可能である。 |
| 親と子の owner | 互いに分離した一意 owner を持つ。 |

**`sample` の選択と所有権。** 復元抽出（replacement）を行わず、部分 Fisher–Yates 選択を行う。入力と返値の owner は次のように扱う。

| 対象 | 所有権 |
| --- | --- |
| 入力 `List<T>` | 借用（borrow）のまま保持する。 |
| 返す `List<T>` | 選択要素を retain した、独立した owner とする。 |

| 失敗条件 | `SampleError` |
| --- | --- |
| `count > values.length` | `CountExceedsLength(requested, available)` |
| 無効な `Rng` | `RngUnavailable` |
| index / list の確保失敗 | `AllocationFailed` |

`sample` は結果のリストが完成した時点で乱数状態を確定する。抽出前の拒否と抽出後の確保失敗では、呼び出し前の乱数状態から続けられる。

`weighted_index` は、各要素が選ばれる確率をその重みと全重みの合計の比とし、選んだ添字を返す。重みが0の要素は選ばれない。固定長整数配列や `&int[]` を渡せる。全ての重みを先頭から検証してから乱数を引くため、`Err` になる呼び出しは乱数状態を進めない。

| `WeightError` | 条件 |
| --- | --- |
| `Empty` | 重みの列が空 |
| `NegativeWeight` | 負の重みを見つけた |
| `ZeroTotal` | 全ての重みが0 |
| `Overflow` | 加算途中の合計が `int` で表せない |
| `RngUnavailable` | ネイティブ ABI に使用できる乱数ハンドルが渡されなかった |

抽選値には、合計未満の値を表せる最小のビット数だけ乱数の上位から取り出す。合計以上の候補は捨てて引き直す。合計1でも乱数を一つ消費し、抽選値は0とする。累積重みが抽選値を初めて超える添字を返す。公開 MIR と Darwin arm64 の LLVM AOT で同じシードと呼び出し順から同じ結果を得る。 [マルコフ連鎖の実行例](../../../docs/examples/numerics/markov_chain/main.reml)

**`shuffle` の更新。** 書き込み借用した `Buffer<T>` の要素を Fisher–Yates でその場で入れ替える。各要素の所有権、バッファの長さと容量、元の格納位置を保ち、ライブビューにも変更が反映される。要素型に `Copy` や `Immutable` の制約はない。長さが0または1なら乱数状態を進めない。借用が競合した場合は `panic` で停止し、要素と乱数状態を保持する。公開 MIR と Darwin arm64 の LLVM AOT で同じシードと呼び出し列に同じ結果を返す。 [Buffer の共有と借用](../collections/reference.md#20-slot-と-buffer-の試験提供)

**実装注記（2026-11-03の静的照合）。** `count` の仕様上の `int` と catalog / ABI の `USize` の対応は F450、list 構築時の確保失敗と owner の経路は F451で照合する。

## 8. Secure random API

```reml
fn bytes(length: int) -> Result<SecretBytes, EntropyError> !{random, security}
fn token(length: int, alphabet: TokenAlphabet) -> Result<SecretText, EntropyError> !{random, security}
```

両 API は、決定的 `Rng` ではなく OS entropy を直接使う。単一結果の上限は1 MiBである。

| 失敗条件 | `EntropyError` |
| --- | --- |
| 上限超過、確保失敗、不正な alphabet tag | `Internal` |
| entropy provider の失敗 | `Unavailable` |

`token` の alphabet default も現行 frontend では表現せず、`TokenAlphabet` を明示引数へ補正する。使用する文字集合は次のとおりである。

| `TokenAlphabet` | 文字集合 |
| --- | --- |
| `UrlSafe` | 英数字と `-_` |
| `Alphanumeric` | 英数字 |
| `HexLower` | `0-9a-f` |

rejection sampling により、剰余 bias を避ける。使用後の一時 entropy buffer は、返却前または error 前に zeroize する。

**実装注記（2026-11-03の静的照合）。** `length` の `int` / `USize` 境界はF450、返却 payload の確保失敗・一時 buffer の全離脱と消去は F452で照合する。source にある buffer の上書きと、最適化後の消去・故障時の typed failure の検証は分けて扱う。

## 9. Effect・capability・target

**効果と状態の境界。** 各 API の効果・動作は、次の範囲で読む。

| 対象 API | 効果・動作 | 境界 |
| --- | --- | --- |
| digest 計算、parse、format、UUID format | 決定的な操作 | I/O や entropy を要求しない。 |
| Digest API（§3）の `update` | `write` | 同節の API のうち、`write` を持つのは `update` だけである。 |
| `constant_time_equal` | `security` | 通常の `bytes` equality の代替ではなく、secret 比較入口として使う。 |
| `v4` | `random` | UUID 生成に entropy を使う。 |
| `v7` | `random`、`time` | UUID 生成に entropy と時刻を使う。 |
| 決定的 `std.random` の state 操作（§6・§7） | `write` | global 状態には触れない。 |
| `seeded` | pure | 明示 seed だけから owner を作る。 |
| `secure.bytes`、`secure.token` | `random`、`security` | 決定的 `Rng` 状態には触れない。 |

UUID 生成の entropy と、決定的 `Rng` は共有しない。

**target ごとの契約。** portable provider は、同じ test vector に対し、Darwin arm64 LLVM AOT と direct runtime で同じ結果を返す。native provider を持たない Wasm target は、symbol 欠落や zero 値 fallback へ進めず、明示的に fail closed にする。

**実装注記（2026-11-03の静的照合）。** この要件、catalog の engine / target 対応表示、旧C2/C3の証拠の対象・時点を F453で対応付ける。過去の限定された成功と、現在の全 API・全 engine・全 OS の対応は区別する。

## 10. 検証要件

以下は、実装 slice が最低限検証する要件である。実施済みの試験一覧とは分けて扱う。

**digest と値の表現・変換。**

| 対象 | 検証する内容 |
| --- | --- |
| digest 計算・text 変換 | SHA-256 / SHA-512 の既知 vector、空入力、複数 chunk、one-shot / stream 同値、invalid hex / length / algorithm、parse / format round trip |
| `Hasher` | move、finish、scope release |
| UUID 表現・変換 | 両 UUID style、byte / text round trip、canonical 拒否、version / variant bit |

**UUID 生成と決定的乱数・sampling。**

| 対象 | 検証する内容 |
| --- | --- |
| UUID 生成 | v7 timestamp |
| `Rng` と基本操作 | seed 再現性、状態前進、`[0,1)`、range 端点と拒否、一意 owner、split 再現性 |
| sampling・更新 | §7の復元抽出なしの選択に従い、sample が同じ入力位置を重ねて選ばないこと。shuffle の multiset 保持 |

**secure random。** 長さ、alphabet、上限、typed failure を検証する。entropy 値そのものを fixture へ固定しない。

**constant-time 検証の境界。** 最適化後機械語の絶対時間を unit test で証明したとは主張しない。provider が secret-dependent early return を持たないことの構造検査と、機能 test を証拠化する。
