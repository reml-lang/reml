target triple = "arm64-apple-darwin"
target datalayout = "e-m:o-i64:64-i128:128-n32:64-S128-Fn32"

declare void @panic(ptr)

define i32 @main(i32 %argc, ptr %argv) {
entry:
  call void @panic(ptr null)
  ret i32 0
}
