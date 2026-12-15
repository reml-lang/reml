#ifndef REML_BINDGEN_TEST_DATA_H
#define REML_BINDGEN_TEST_DATA_H

#include <stdint.h>
#include <stddef.h>

struct SensorLabel { char name[16]; size_t length; };

struct SettingsBits {
    unsigned int level : 3;
    signed int delta : 4;
    unsigned int : 0;
    unsigned int neighbor : 5;
};

enum StatusCode { STATUS_READY = 2 + 1, STATUS_RESET = -1 };

int64_t read_status(enum StatusCode status);
int64_t read_plain_char(char value);
int32_t run_increment(int32_t (*operation)(int32_t), int32_t value);

#endif
