#include <stdint.h>
#include <stdio.h>

void *reml_verify_ffi_allocate(int64_t);
void reml_verify_ffi_destroy(void *);
int64_t reml_verify_ffi_release_count(void);
int64_t reml_verify_ffi_take(void *, const int64_t *, void *);

#ifndef REML_VERIFY_FFI_ORACLE
#include "check-extern-owned.c"

void *reml_verify_ffi_allocate_readonly(int64_t value) {
    return reml_verify_ffi_allocate(value);
}

int64_t reml_verify_ffi_take(void *left, const int64_t *view, void *right) {
    int64_t result = *(int64_t *)left + *view + *(int64_t *)right;
    *(int64_t *)left += 1;
    reml_verify_ffi_destroy(left);
    reml_verify_ffi_destroy(right);
    return result;
}

int64_t reml_verify_ffi_reject_pair(const void *left, const void *right) {
    (void)left;
    (void)right;
    puts("拒否予定の C 呼び出しに到達");
    fflush(stdout);
    return 99;
}

int64_t reml_verify_ffi_reject_one(const void *value) {
    return reml_verify_ffi_reject_pair(value, NULL);
}

void reml_verify_ffi_wrong_destroy(void *value) {
    (void)value;
    puts("別の解放関数に到達");
    fflush(stdout);
}
#else
int main(void) {
    void *left = reml_verify_ffi_allocate(39);
    void *view = reml_verify_ffi_allocate(2);
    void *right = reml_verify_ffi_allocate(1);
    if (!left || !view || !right) return 1;
    int64_t result = reml_verify_ffi_take(left, view, right);
    reml_verify_ffi_destroy(view);
    return reml_verify_ffi_release_count() == 3 ? (int)result : 2;
}
#endif
