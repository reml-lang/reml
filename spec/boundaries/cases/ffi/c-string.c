#include <stdint.h>
#include <stdio.h>
#include <string.h>

uint32_t read_label(const char *value) {
    puts("C string entered");
    return strcmp(value, "Reml\xe2\x9c\x93") == 0 ? 42 : 0;
}
