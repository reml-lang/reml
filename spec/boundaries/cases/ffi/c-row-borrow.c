#include <stddef.h>
#include <stdint.h>
#include <stdio.h>

_Static_assert(sizeof(uint16_t[4]) == 8, "row stride");

uint32_t read_rows(const uint16_t (*rows)[4], size_t count) {
    if (count == 0) {
        return rows == NULL ? 10 : 20;
    }
    puts("C rows entered");
    uint32_t sum = 0;
    for (size_t row = 0; row < count; ++row) {
        for (size_t column = 0; column < 4; ++column) {
            sum += rows[row][column];
        }
    }
    return sum;
}
