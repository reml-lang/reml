/* 実際に生成した module.o を、割り当てカウンタ付きで再リンクする。 */
#include "reml_runtime.h"
#include <stdio.h>
#include <stdlib.h>

#ifndef REML_OWNER_LABEL
#define REML_OWNER_LABEL "文字列"
#endif
#ifndef REML_EXPECTED_ALLOCATIONS
/* string-lifecycle の初期値と置換が各1件、ループ20回で各2件。 */
#define REML_EXPECTED_ALLOCATIONS 42
#endif

static size_t initial_allocations;
static size_t initial_frees;

static void check_counts(void) {
    size_t allocations = reml_debug_get_alloc_count() - initial_allocations;
    size_t frees = reml_debug_get_free_count() - initial_frees;
    fprintf(stderr, REML_OWNER_LABEL "の割り当て=%zu 解放=%zu\n", allocations, frees);
    if (allocations != REML_EXPECTED_ALLOCATIONS || frees != allocations) {
        abort();
    }
}

__attribute__((constructor))
static void register_check(void) {
    initial_allocations = reml_debug_get_alloc_count();
    initial_frees = reml_debug_get_free_count();
    if (atexit(check_counts) != 0) {
        abort();
    }
}
