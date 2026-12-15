#ifndef REML_GAMEHOST_WAVE_H
#define REML_GAMEHOST_WAVE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

/* 音源を登録するまでだけ入力を借用する。RIFF の各値はリトルエンディアン。 */
typedef struct {
    const uint8_t *data;
    uint32_t size, rate;
    uint16_t channels, bits;
} gh_pcm;

static uint16_t gh_u16(const uint8_t *p)
{
    return (uint16_t)(p[0] | ((uint16_t)p[1] << 8));
}

static uint32_t gh_u32(const uint8_t *p)
{
    return gh_u16(p) | ((uint32_t)gh_u16(p + 2) << 16);
}

static bool gh_wave(const uint8_t *bytes, size_t count, gh_pcm *out)
{
    if (!bytes || !out || count < 12 || count > INT32_MAX ||
        memcmp(bytes, "RIFF", 4) || memcmp(bytes + 8, "WAVE", 4) ||
        gh_u32(bytes + 4) != count - 8) return false;
    gh_pcm pcm = {0};
    for (size_t i = 12; i < count;) {
        if (count - i < 8) return false;
        const uint8_t *tag = bytes + i;
        const uint32_t n = gh_u32(tag + 4);
        i += 8;
        if (n > count - i || (n & 1u) > count - i - n) return false;
        const uint8_t *p = bytes + i;
        if (!memcmp(tag, "fmt ", 4)) {
            if (pcm.rate || n < 16 || gh_u16(p) != 1) return false;
            pcm.channels = gh_u16(p + 2);
            pcm.rate = gh_u32(p + 4);
            pcm.bits = gh_u16(p + 14);
            if ((pcm.channels != 1 && pcm.channels != 2) ||
                (pcm.bits != 8 && pcm.bits != 16) || !pcm.rate || pcm.rate > INT32_MAX)
                return false;
            const uint16_t stride = pcm.channels * pcm.bits / 8;
            if (gh_u16(p + 12) != stride || gh_u32(p + 8) != (uint64_t)pcm.rate * stride)
                return false;
        } else if (!memcmp(tag, "data", 4)) {
            if (!pcm.rate || pcm.data || !n || n % (pcm.channels * pcm.bits / 8)) return false;
            pcm.data = p;
            pcm.size = n;
        }
        i += n + (n & 1u);
    }
    if (!pcm.data) return false;
    *out = pcm;
    return true;
}
#endif
