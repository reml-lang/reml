# RPPETH-G7 公開統合fixture evidence

判定日時: `2026-08-25 21:59 JST`

## fuzz callback・縮小・再現情報

`tests/examples/practical/std_tools_test/fuzz/basic_ok.reml`は公開`reml test --engine mir --report json`でexit 0となり、`main_executed=true`、`operation_count=2`、`generated_count=4`、`max_cases=4`、`max_bytes=8`、`seed_hex=73656564`、`termination=exited`を返した。nested callback内の`Text.as_bytes`はcanonical `std.text.as_bytes`へ解決され、`std.tools.test.fuzz_bytes`のownerまで到達する。

`docs/books/programming/examples/V12/probes/fuzz_failure.reml`は意図した失敗fixtureである。同一commandを2回実行し、両方ともexit 1、次のfailure artifactが完全一致した。

| field | value |
| --- | --- |
| diagnostic code | `test.failed` |
| seed | `6661696c7572652d73656564` |
| original input | `4b67` |
| shrunk input | empty byte sequence |
| shrink attempts | `2` |
| case index | `0` |
| max cases / max bytes | `4` / `8` |
| termination | `exited` |

test reportは同じsource、engine、profile、report形式を含む`reproduction_command`を保存する。ここでいうartifactはchecked-in corpus fileではなく、公開`reml.test-report/1`内の構造化failure assertionである。

## V12-E004 List変更とnested settings

`docs/books/programming/examples/V12/runnable/sprout_list_service.reml`を`V12-E004`として教材manifestへ登録した。`Settings { ports, enabled }`を持つnamed record `Service { name, settings }`を定義し、`service()`の公開型を`Parser<Service>`とした。tuple payloadからrecordを作るcallbackはnamed function `make_service`として渡す。

fixtureは`std.parse.sep_by`で整数文字列表現を読み、次を`main`の値oracleで検査する。

- 成功: 空、1要素、複数要素、空白・コメントtrivia、Service統合。
- 失敗: 閉じ忘れ、comma欠落、末尾comma、異種要素、誤った入れ子。
- payload: name、portsの順序と値、nested enabled値。

公開CLI結果はcheck exit 0、test exit 0、run exit 0、`main_executed=true`、`stdout="V12 sprout-list-service=ok\n"`である。test reportの`operation_count=262`、`termination=exited`も固定した。

## 新たに観測したlowering境界

返却型がmethod chainの外側からだけ決まる無注釈lambdaへ複雑なrecord bodyを直接書くと、frontendはcallback bodyを`kind=unknown`のMIRへ落とし、interpreter prelinkは`execution.mir.variant_unsupported`でfail closedした。一方、縮小した単純record lambdaはlowerでき、named function callbackは`MapFunction`として実行できる。

E004はnamed function callbackとnested tuple accessのinline評価を接続することで、named record `Parser<Service>`を公開MIRで完走した。無注釈lambda expected-signature推論の残る境界は`RPPETH-F015`としてG9で分類する。
