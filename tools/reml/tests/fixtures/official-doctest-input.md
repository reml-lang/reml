# ケース別doctestの実行対照

```reml
fn main() -> Int { let _ = println("evaluated"); 0 }
```

```reml
// doctest:skip 依存先が準備中
fn main( {{
```

```reml
use std.testing as Testing
fn main() -> Int {
  match Testing.assert_equal("given", "expected") with
    | Ok(_) -> 0
    | Err(failure) -> { let _ = println(failure.message); 42 }
}
```

```reml
fn main( {{
```

```reml
fn main() -> Int { 0 }
```
