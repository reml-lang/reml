# Base library

[日本語](README.ja.md)

`base` is the lowest of the three layers of the standard library. It holds what `std` itself needs, and the only C library it uses is the standard C library. The rules are in [Standard library layers](../std/layers.md).

| Module | Contents |
| --- | --- |
| [`base.builtin`](builtin/reference.md) | Basic operations on `Option`, `Result`, `List`, `Map`, `Iter`, `Buffer`, and `Slot` |
| [`base.intrinsics`](intrinsics/reference.md) | Reading, writing, and moving C pointers, atomic operations, lending values to C, overflow-aware integer arithmetic, bit operations, and checked numeric conversion |
| [`base.runtime`](runtime/reference.md) | Operations used only by the compiler and the standard library implementation. Programs cannot import them |
