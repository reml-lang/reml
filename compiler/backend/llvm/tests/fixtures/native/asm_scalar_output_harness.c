#include <stdint.h>

extern int64_t capture_register(void);

/* The backend also emits a generic closure wrapper for every Reml function. */
void *reml_box_i64(int64_t value) {
    (void)value;
    return 0;
}

int main(void) {
    (void)capture_register();
    return 0;
}
