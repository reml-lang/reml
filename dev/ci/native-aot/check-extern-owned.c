#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

void *reml_verify_ffi_allocate(int64_t value);
int64_t reml_verify_ffi_read_owned(const int64_t *pointer);
int64_t reml_verify_ffi_release_count(void);
void reml_verify_ffi_destroy(void *pointer);

#ifndef REML_VERIFY_FFI_ORACLE
static int64_t release_count;

void *reml_verify_ffi_allocate(int64_t value) {
    if (value == -1) return NULL;
    if (value == -2) {
        unsigned char *storage = malloc(sizeof(int64_t) + 1);
        return storage ? storage + 1 : NULL;
    }
    int64_t *pointer = malloc(sizeof(*pointer));
    if (pointer) *pointer = value;
    return pointer;
}

int64_t reml_verify_ffi_read_owned(const int64_t *pointer) {
    return *pointer;
}

int64_t reml_verify_ffi_release_count(void) {
    return release_count;
}

void reml_verify_ffi_destroy(void *pointer) {
    ++release_count;
    if ((uintptr_t)pointer % _Alignof(int64_t) != 0) {
        puts("未整列の返却を解放");
        fflush(stdout);
        free((unsigned char *)pointer - 1);
        return;
    }
    printf("解放 %lld\n", (long long)*(int64_t *)pointer);
    fflush(stdout);
    free(pointer);
}
#else
int main(void) {
    void *pointer = reml_verify_ffi_allocate(42);
    if (!pointer) return 1;
    const int64_t value = reml_verify_ffi_read_owned(pointer);
    reml_verify_ffi_destroy(pointer);
    return reml_verify_ffi_release_count() == 1 ? (int)value : 2;
}
#endif
