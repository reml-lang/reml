#include "audiomix.h"
#include <math.h>
#include <stdio.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s\n", __LINE__, #x); return 1; } } while (0)

int main(void)
{
    const float in[] = {-1.5f, 1.5f, -1, 1, -1.0f / 65536, 1.0f / 65536, 0, 0.25f};
    const uint8_t expected[] = {0,128,255,127,0,128,255,127,255,255,1,0,0,0,0,32};
    uint8_t bytes[80], copy[80];
    am_format f, g;
    size_t size;
    uint64_t clipped;
    float out[8];
    for (int i = 0; i < 4; ++i) {
        f.rate = i < 2 ? 44100 : 48000;
        f.channels = 1 + i % 2;
        f.frames = 8 / f.channels;
        CHECK(am_wav_size(f, &size) == AM_OK && size == 60);
        CHECK(am_wav_write(f, in, bytes, size - 1, &clipped) == AM_CAPACITY);
        CHECK(am_wav_write(f, in, bytes, size, &clipped) == AM_OK && clipped == 2);
        CHECK(memcmp(bytes + 44, expected, 16) == 0);
        CHECK(am_wav_info(bytes, size, &g) == AM_OK && f.rate == g.rate &&
              f.frames == g.frames && f.channels == g.channels);
        CHECK(am_wav_read(bytes, size, out, 7) == AM_CAPACITY);
        CHECK(am_wav_read(bytes, size, out, 8) == AM_OK);
        CHECK(am_wav_write(g, out, copy, size, &clipped) == AM_OK && !clipped);
        CHECK(memcmp(copy, bytes, size) == 0);
        for (size_t n = 0; n < size; ++n) CHECK(am_wav_info(bytes, n, &g) == AM_TRUNCATED);
    }
    memcpy(copy + 12, "JUNK\1\0\0\0X\0", 10);
    memcpy(copy + 22, bytes + 12, 48);
    copy[4] += 10;
    CHECK(am_wav_info(copy, 70, &g) == AM_OK);
    copy[16] = 255;
    CHECK(am_wav_info(copy, 70, &g) == AM_MALFORMED);
    const unsigned malformed[] = {0, 4, 12, 16, 28, 32, 36, 40};
    for (unsigned i = 0; i < sizeof(malformed) / sizeof(*malformed); ++i) {
        memcpy(copy, bytes, size);
        copy[malformed[i]] ^= 1;
        CHECK(am_wav_info(copy, size, &g) != AM_OK);
    }
    const unsigned unsupported[] = {20, 22, 24, 34};
    for (unsigned i = 0; i < sizeof(unsupported) / sizeof(*unsupported); ++i) {
        memcpy(copy, bytes, size);
        copy[unsupported[i]] ^= 1;
        CHECK(am_wav_info(copy, size, &g) == AM_UNSUPPORTED);
    }
    float invalid[] = {0, NAN, INFINITY, -INFINITY};
    f.frames = 2;
    CHECK(am_wav_write(f, invalid, copy, size, &clipped) == AM_INVALID);
    CHECK(am_limit(invalid, 4) == 3 && !invalid[1] && invalid[2] == 1 && invalid[3] == -1);
    f.frames = UINT64_MAX;
    CHECK(am_wav_size(f, &size) == AM_CAPACITY);
    f.frames = 0;
    CHECK(am_wav_write(f, NULL, bytes, 44, &clipped) == AM_OK);
    CHECK(am_wav_info(bytes, 44, &g) == AM_OK && !g.frames);
    return 0;
}
