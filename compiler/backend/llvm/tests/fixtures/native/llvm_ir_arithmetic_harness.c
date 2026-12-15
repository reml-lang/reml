#include <stdint.h>

extern int64_t llvm_add_one(void);

void *reml_box_i64(int64_t value) {
    (void)value;
    return 0;
}

int main(void) {
    return llvm_add_one() == 2 ? 0 : 1;
}
