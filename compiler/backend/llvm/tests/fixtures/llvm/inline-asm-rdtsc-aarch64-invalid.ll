; Permanent negative fixture for the native embedding target contract.
; `rdtsc` and the `{ax}` / `{dx}` registers belong to x86_64 and must never be
; passed through while compiling an aarch64 module.
target triple = "arm64-apple-darwin"

define i64 @read_tsc_on_wrong_target() {
entry:
  %parts = call { i32, i32 } asm sideeffect "rdtsc", "={ax},={dx},~{dirflag},~{fpsr},~{flags}"()
  %lo = extractvalue { i32, i32 } %parts, 0
  %hi = extractvalue { i32, i32 } %parts, 1
  %lo64 = zext i32 %lo to i64
  %hi64 = zext i32 %hi to i64
  %shifted = shl i64 %hi64, 32
  %value = or i64 %shifted, %lo64
  ret i64 %value
}
