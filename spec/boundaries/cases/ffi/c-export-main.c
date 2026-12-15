#include "reml_exports.h"
#include <stddef.h>

int main(void) {
    uint16_t small = 0;
    int64_t number = -7;
    if (reml_sum16(20, 22, &small) != REML_EXPORT_INVALID
        || reml_export_initialize() != REML_EXPORT_OK
        || reml_noop() != REML_EXPORT_OK
        || reml_sum16(20, 22, NULL) != REML_EXPORT_INVALID
        || reml_calculate(0, &number) != REML_EXPORT_PANIC
        || number != -7
        || reml_calculate(1, &number) != REML_EXPORT_OK
        || number != 42
        || reml_sum16(20, 22, &small) != REML_EXPORT_OK) {
        return 1;
    }
    reml_export_shutdown();
    return reml_noop() == REML_EXPORT_INVALID ? small : 2;
}
