#include "audiomix.h"
#include <math.h>

am_result am_length(am_extent mode, uint64_t input, uint64_t tail, uint64_t end, uint64_t *frames)
{
    if (!frames) return AM_INVALID;
    switch (mode) {
    case AM_INPUT: end = input; break;
    case AM_TAIL:
        if (input == AM_FOREVER || tail == AM_FOREVER) return AM_UNBOUNDED;
        if (tail >= AM_FOREVER - input) return AM_CAPACITY;
        end = input + tail;
        break;
    case AM_EXPLICIT: break;
    default: return AM_INVALID;
    }
    if (end == AM_FOREVER) return AM_UNBOUNDED;
    *frames = end;
    return AM_OK;
}

am_result am_convert_size(am_format f, uint32_t rate, uint64_t *frames)
{
    if (!frames) return AM_INVALID;
    if ((f.channels != 1 && f.channels != 2) || (f.rate != 44100 && f.rate != 48000) ||
        (rate != 44100 && rate != 48000)) return AM_UNSUPPORTED;
    if (f.frames > SIZE_MAX / sizeof(float) / f.channels) return AM_CAPACITY;
    /* 出力時刻が入力末尾より手前なら最後の1フレームも含める。 */
    *frames = f.frames / f.rate * rate + (f.frames % f.rate * rate + f.rate - 1) / f.rate;
    return AM_OK;
}

static double sample(const float *p, uint32_t src, uint32_t dst, uint32_t ch)
{
    if (src == 1) return p[0];
    if (dst == 1) return (p[0] + (double)p[1]) * 0.5;
    return p[ch];
}

am_result am_convert(am_format f, const float *input, uint32_t rate, uint32_t channels,
                     float *output, size_t capacity)
{
    uint64_t frames;
    am_result r = am_convert_size(f, rate, &frames);
    if (r != AM_OK) return r;
    if (channels != 1 && channels != 2) return AM_UNSUPPORTED;
    if (frames > capacity / channels || frames > SIZE_MAX / sizeof(float) / channels)
        return AM_CAPACITY;
    if (frames && (!input || !output)) return AM_INVALID;
    for (size_t i = 0; i < f.frames * f.channels; ++i)
        if (!isfinite(input[i])) return AM_INVALID;
    for (uint64_t i = 0; i < frames; ++i) {
        uint64_t phase = i % rate * f.rate;
        uint64_t j = i / rate * f.rate + phase / rate;
        const float *a = input + j * f.channels;
        const float *b = j + 1 < f.frames ? a + f.channels : a;
        double frac = (double)(phase % rate) / rate;
        for (uint32_t ch = 0; ch < channels; ++ch) {
            double x = sample(a, f.channels, channels, ch);
            double y = sample(b, f.channels, channels, ch);
            *output++ = (float)(x + (y - x) * frac);
        }
    }
    return AM_OK;
}
