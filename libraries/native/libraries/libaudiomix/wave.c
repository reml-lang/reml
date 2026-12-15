#include "audiomix.h"

#include <math.h>
#include <string.h>

static uint16_t read16(const uint8_t *p)
{
    return (uint16_t)(p[0] | ((uint16_t)p[1] << 8));
}

static uint32_t read32(const uint8_t *p)
{
    return read16(p) | ((uint32_t)read16(p + 2) << 16);
}

static void write16(uint8_t *p, uint16_t n)
{
    p[0] = (uint8_t)n;
    p[1] = (uint8_t)(n >> 8);
}

static void write32(uint8_t *p, uint32_t n)
{
    write16(p, (uint16_t)n);
    write16(p + 2, (uint16_t)(n >> 16));
}

static int supported(am_format f)
{
    return (f.rate == 44100 || f.rate == 48000) && (f.channels == 1 || f.channels == 2);
}

static am_result parse(const uint8_t *src, size_t bytes, am_format *out, const uint8_t **data)
{
    if (!src || !out) return AM_INVALID;
    if (bytes < 12) return AM_TRUNCATED;
    if (memcmp(src, "RIFF", 4) || memcmp(src + 8, "WAVE", 4)) return AM_MALFORMED;
    uint32_t declared = read32(src + 4);
    if (declared > bytes - 8) return AM_TRUNCATED;
    if (declared != bytes - 8) return AM_MALFORMED;

    am_format f = {0};
    const uint8_t *pcm = NULL;
    uint32_t length = 0;
    for (size_t pos = 12; pos < bytes;) {
        if (bytes - pos < 8) return AM_MALFORMED;
        const uint8_t *tag = src + pos;
        size_t n = read32(tag + 4);
        pos += 8;
        if (n > bytes - pos || (n & 1) > bytes - pos - n) return AM_MALFORMED;
        const uint8_t *p = src + pos;
        if (!memcmp(tag, "fmt ", 4)) {
            if (f.rate || n < 16) return AM_MALFORMED;
            f.channels = read16(p + 2);
            f.rate = read32(p + 4);
            if (!supported(f) || read16(p) != 1 || read16(p + 14) != 16) return AM_UNSUPPORTED;
            if (read16(p + 12) != 2 * f.channels ||
                read32(p + 8) != 2 * f.channels * f.rate) return AM_MALFORMED;
        } else if (!memcmp(tag, "data", 4)) {
            if (pcm) return AM_MALFORMED;
            pcm = p;
            length = (uint32_t)n;
        }
        pos += n + (n & 1);
    }
    if (!pcm || !f.rate || length % (2 * f.channels)) return AM_MALFORMED;
    f.frames = length / (2 * f.channels);
    *out = f;
    if (data) *data = pcm;
    return AM_OK;
}

am_result am_wav_info(const uint8_t *src, size_t bytes, am_format *format)
{
    return parse(src, bytes, format, NULL);
}

am_result am_wav_read(const uint8_t *src, size_t bytes, float *output, size_t samples)
{
    am_format f;
    const uint8_t *pcm;
    am_result r = parse(src, bytes, &f, &pcm);
    if (r != AM_OK) return r;
    uint64_t count = f.frames * f.channels;
    if (count > samples || count > SIZE_MAX / sizeof(float)) return AM_CAPACITY;
    if (count && !output) return AM_INVALID;
    for (size_t i = 0; i < count; ++i) {
        int32_t v = read16(pcm + 2 * i);
        output[i] = (v >= 32768 ? v - 65536 : v) / 32768.0f;
    }
    return AM_OK;
}

am_result am_wav_size(am_format f, size_t *bytes)
{
    if (!bytes) return AM_INVALID;
    if (!supported(f)) return AM_UNSUPPORTED;
    if (f.frames > (UINT32_MAX - 36) / (2 * f.channels) ||
        f.frames > (SIZE_MAX - 44) / (2 * f.channels)) return AM_CAPACITY;
    *bytes = 44 + (size_t)f.frames * f.channels * 2;
    return AM_OK;
}

static float limit(float x, uint64_t *clipped)
{
    if (x >= -1 && x <= 1) return x;
    ++*clipped;
    return isnan(x) ? 0.0f : (x > 0 ? 1.0f : -1.0f);
}

uint64_t am_limit(float *samples, size_t count)
{
    uint64_t clipped = 0;
    for (size_t i = 0; i < count; ++i) samples[i] = limit(samples[i], &clipped);
    return clipped;
}

am_result am_wav_write(am_format f, const float *input, uint8_t *dst,
                       size_t bytes, uint64_t *clipped)
{
    size_t size;
    am_result r = am_wav_size(f, &size);
    if (r != AM_OK) return r;
    size_t count = (size - 44) / 2;
    if (bytes < size || count > SIZE_MAX / sizeof(float)) return AM_CAPACITY;
    if (!dst || !clipped || (count && !input)) return AM_INVALID;
    for (size_t i = 0; i < count; ++i) if (!isfinite(input[i])) return AM_INVALID;
    memcpy(dst, "RIFF", 4);
    write32(dst + 4, (uint32_t)(size - 8));
    memcpy(dst + 8, "WAVEfmt ", 8);
    write32(dst + 16, 16);
    write16(dst + 20, 1);
    write16(dst + 22, (uint16_t)f.channels);
    write32(dst + 24, f.rate);
    write32(dst + 28, f.rate * f.channels * 2);
    write16(dst + 32, (uint16_t)(2 * f.channels));
    write16(dst + 34, 16);
    memcpy(dst + 36, "data", 4);
    write32(dst + 40, (uint32_t)(size - 44));
    *clipped = 0;
    for (size_t i = 0; i < count; ++i) {
        float v = limit(input[i], clipped);
        long n = lroundf(v * 32768.0f);
        write16(dst + 44 + i * 2, (uint16_t)(n > 32767 ? 32767 : n));
    }
    return AM_OK;
}
