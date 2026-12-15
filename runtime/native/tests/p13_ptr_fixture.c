#include <stdint.h>
#include <stdlib.h>

void *reml_p13_ptr_allocate(void) {
  int64_t *value = malloc(sizeof(int64_t));
  if (value != NULL) {
    *value = 42;
  }
  return value;
}

int64_t reml_p13_ptr_release(void *pointer) {
  free(pointer);
  return 0;
}
