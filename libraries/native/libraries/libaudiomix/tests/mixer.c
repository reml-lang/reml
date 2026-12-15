#include "audiomix.h"
#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s\n", __LINE__, #x); return 1; } } while (0)

static int lifetime(void)
{
    const float pulse[2] = {1, 1};
    am_mixer *m;
    CHECK(am_create(48000, 2, 1, 2, &m) == AM_OK);
    am_voice a, b;
    am_event e;
    am_cue c = {pulse, 1, 0, 4, 1, 1, 0.5f, -1};
    float out[8];
    CHECK(am_bus_gain(m, 1, 0.5f) == AM_OK);
    CHECK(am_play(m, c, &a) == AM_OK);
    CHECK(am_play(m, c, &b) == AM_CAPACITY);
    CHECK(am_render(m, out, 2) == AM_OK);
    CHECK(out[0] == 0.25f && out[1] == 0 && out[2] == 0.1875f && out[3] == 0);
    CHECK(am_bus_gain(m, 1, 1) == AM_OK);
    CHECK(am_render(m, out, 1) == AM_OK && out[0] == 0.25f && out[1] == 0);
    CHECK(am_stop(m, a, 3) == AM_OK);
    CHECK(am_play(m, c, &b) == AM_LATE);
    c.start = 3;
    c.fade = 0;
    c.pan = 1;
    CHECK(am_poll(m, &e) && e.kind == AM_START && e.frame == 0);
    CHECK(am_play(m, c, &b) == AM_CAPACITY);
    CHECK(am_poll(m, &e) && e.kind == AM_STOP && e.frame == 3);
    CHECK(am_play(m, c, &b) == AM_OK && a.generation != b.generation);
    CHECK(am_stop(m, a, 3) == AM_STALE);
    CHECK(am_render(m, out, 2) == AM_OK && out[0] == 0 && out[1] == 0.5f && out[3] == 0.5f);
    am_stop_all(m);
    am_stop_all(m);
    CHECK(am_render(m, out, 1) == AM_OK && !out[0] && !out[1]);
    CHECK(am_poll(m, &e) && e.kind == AM_START && e.frame == 3);
    CHECK(am_poll(m, &e) && e.kind == AM_STOP && e.frame == 5);
    CHECK(!am_poll(m, &e));
    c.start = 99;
    CHECK(am_play(m, c, &a) == AM_OK);
    am_stop_all(m);
    CHECK(am_poll(m, &e) && e.kind == AM_CANCEL && e.frame == 6);
    CHECK(!am_poll(m, &e));
    am_destroy(m);
    return 0;
}

static int order(unsigned split)
{
    am_mixer *m;
    CHECK(am_create(44100, 1, 3, 1, &m) == AM_OK);
    const float x = 0.25f;
    am_cue c = {&x, 1, 0, 0, 0, 1, 1, 0};
    am_voice a, b, d;
    CHECK(am_play(m, c, &a) == AM_OK);
    CHECK(am_play(m, c, &b) == AM_OK);
    CHECK(am_stop(m, b, 2) == AM_OK);
    c.start = 2;
    CHECK(am_play(m, c, &d) == AM_OK);
    CHECK(am_stop(m, a, 9) == AM_OK);
    CHECK(am_stop(m, a, 2) == AM_OK);
    CHECK(am_stop(m, d, 3) == AM_OK);
    float out[10];
    CHECK(am_render(m, out, split) == AM_OK);
    CHECK(am_render(m, out + split, 10 - split) == AM_OK);
    CHECK(out[0] == 0.5f && out[1] == 0.5f && out[2] == 0.25f);
    for (int i = 3; i < 10; ++i) CHECK(!out[i]);
    am_event e;
    const unsigned ids[] = {0, 1, 1, 2, 0, 2}, t[] = {0, 0, 2, 2, 2, 3};
    const am_kind kinds[] = {AM_START, AM_START, AM_STOP, AM_START, AM_STOP, AM_STOP};
    for (unsigned i = 0; i < 6; ++i)
        CHECK(am_poll(m, &e) && e.voice.slot == ids[i] && e.kind == kinds[i] && e.frame == t[i]);
    CHECK(!am_poll(m, &e));
    c.start = 12;
    CHECK(am_play(m, c, &a) == AM_OK);
    CHECK(am_stop(m, a, 11) == AM_OK);
    CHECK(am_render(m, out, 5) == AM_OK && !out[2]);
    CHECK(am_poll(m, &e) && e.kind == AM_CANCEL && e.frame == 11 && !am_poll(m, &e));
    am_destroy(m);
    return 0;
}

static int lengths(void)
{
    uint64_t n;
    CHECK(am_length(AM_INPUT, 384000, AM_FOREVER, 0, &n) == AM_OK && n == 384000);
    CHECK(am_length(AM_TAIL, 384000, 90000, 0, &n) == AM_OK && n == 474000);
    CHECK(am_length(AM_TAIL, 384000, AM_FOREVER, 0, &n) == AM_UNBOUNDED);
    CHECK(am_length(AM_INPUT, AM_FOREVER, 0, 0, &n) == AM_UNBOUNDED);
    CHECK(am_length(AM_EXPLICIT, AM_FOREVER, AM_FOREVER, 320, &n) == AM_OK && n == 320);
    CHECK(am_length(AM_TAIL, AM_FOREVER - 1, 2, 0, &n) == AM_CAPACITY);
    for (int pass = 0; pass < 2; ++pass) {
        unsigned src = pass ? 48000 : 44100, dst = pass ? 44100 : 48000;
        am_format f = {src, 1, src / 100};
        float in[480], stereo[960], mono[480];
        for (unsigned i = 0; i < f.frames; ++i) in[i] = i / 512.0f;
        CHECK(am_convert_size(f, dst, &n) == AM_OK && n == dst / 100);
        CHECK(am_convert(f, in, dst, 2, stereo, 2 * n - 1) == AM_CAPACITY);
        CHECK(am_convert(f, in, dst, 2, stereo, 960) == AM_OK);
        CHECK(am_convert((am_format){dst, 2, n}, stereo, dst, 1, mono, 480) == AM_OK);
        double max = 0;
        for (unsigned i = 0; i < n; ++i) {
            double expected = fmin((double)i * src / dst, f.frames - 1) / 512;
            double error = fabs(mono[i] - expected);
            if (error > max) max = error;
            CHECK(error <= 0x1p-25 && stereo[2*i] == mono[i] && stereo[2*i+1] == mono[i]);
        }
        printf("%u → %u 最大絶対誤差 %.10g\n", src, dst, max);
    }
    return 0;
}

static int reflections(void)
{
    am_mixer *m;
    CHECK(am_create(48000, 2, 5, 1, &m) == AM_OK);
    am_voice voice;
    float pulse[2] = {1, 1}, out[254];
    for (unsigned i = 1; i <= 5; ++i) {
        am_cue c = {pulse, 1, i * 18000, 0, 0, 0, 1, i % 2 ? -1 : 1};
        CHECK(am_play(m, c, &voice) == AM_OK);
    }
    for (unsigned pos = 0; pos < 474000;) {
        unsigned count = 474000 - pos < 127 ? 474000 - pos : 127;
        CHECK(am_render(m, out, count) == AM_OK);
        for (unsigned j = 0; j < count; ++j) {
            unsigned t = pos + j;
            int active = t && t <= 90000 && !(t % 18000);
            CHECK(out[2*j] == (active && t / 18000 % 2));
            CHECK(out[2*j+1] == (active && !(t / 18000 % 2)));
        }
        pos += count;
    }
    CHECK(am_position(m) == 474000);
    am_destroy(m);
    return 0;
}

static int ducking(void)
{
    am_mixer *m;
    CHECK(am_create(48000, 1, 1, 1, &m) == AM_OK);
    const float sample = 1;
    am_cue cue = {&sample, 1, 0, 0, 0, 1, 1, 0};
    am_voice v;
    CHECK(am_play(m, cue, &v) == AM_OK);
    float out[8];
    CHECK(am_duck(m, 0, 0.5f, 4, 3, 4) == AM_OK);
    CHECK(am_render(m, out, 2) == AM_OK && out[0] == 1 && out[1] == 0.875f);
    CHECK(am_duck(m, 0, 0.5f, 4, 3, 4) == AM_OK);
    CHECK(am_render(m, out, 4) == AM_OK && out[0] == 0.75f && out[2] == 0.5f);
    CHECK(am_bus_gain(m, 0, 0.5f) == AM_OK);
    CHECK(am_duck(m, 0, 0.5f, 4, 3, 4) == AM_OK);
    CHECK(am_render(m, out, 8) == AM_OK);
    CHECK(out[0] == 0.25f && out[3] == 0.25f && out[5] == 0.375f && out[7] == 0.5f);
    am_destroy(m);
    return 0;
}

static int loops(void)
{
    const float a[] = {1, 0.5f}, b = 0.25f;
    am_mixer *m;
    CHECK(am_create(48000, 1, 2, 1, &m) == AM_OK);
    am_cue cues[] = {{a, 2, 0, 0, 0, 1, 1, 0}, {&b, 1, 0, 0, 0, 1, 1, 0}};
    am_voice first, voices[2] = {{0, 0}, {0, 0}};
    float out[8];
    CHECK(am_change_loops(m, NULL, 0, cues, &first, 1) == AM_OK);
    CHECK(am_render(m, out, 3) == AM_OK && out[2] == 1);
    am_exit exits[] = {{first, 4}, {first, 2}};
    cues[0].start = cues[1].start = 3;
    CHECK(am_change_loops(m, exits, 1, cues, voices, 2) == AM_CAPACITY);
    CHECK(am_change_loops(m, exits, 2, NULL, NULL, 0) == AM_INVALID);
    CHECK(!voices[0].generation && !voices[1].generation);
    CHECK(am_render(m, out, 3) == AM_OK && out[0] == 0.5f && out[1] == 1 && out[2] == 0.5f);
    cues[1].start = 6;
    CHECK(am_change_loops(m, exits, 1, cues + 1, voices, 1) == AM_OK);
    CHECK(am_change_loops(m, exits, 1, NULL, NULL, 0) == AM_STALE);
    CHECK(am_render(m, out, 6) == AM_OK);
    CHECK(out[0] == 1.25f && out[1] == 0.625f && out[2] == 0.75f &&
          out[3] == 0.375f && out[4] == 0.25f && out[5] == 0.25f);
    am_event e;
    CHECK(am_poll(m, &e) && e.kind == AM_START && e.frame == 0);
    CHECK(am_poll(m, &e) && e.kind == AM_START && e.frame == 6);
    CHECK(am_poll(m, &e) && e.kind == AM_STOP && e.frame == 10);
    CHECK(!am_poll(m, &e));
    am_stop_all(m);
    CHECK(am_poll(m, &e) && e.kind == AM_STOP);
    cues[1].start = 12;
    CHECK(am_change_loops(m, NULL, 0, cues + 1, voices, 1) == AM_OK);
    CHECK(voices[0].slot == first.slot && voices[0].generation != first.generation);
    CHECK(am_render(m, out, 1) == AM_OK && out[0] == 0.25f);
    am_destroy(m);
    return 0;
}

/* 各呼出しの直前にだけ次の PCM を用意する。読み置きがあれば後半が無音になる。 */
static int generated(void)
{
    am_mixer *m;
    am_voice voice;
    float pcm[1024] = {0}, out[1024];
    CHECK(am_create(48000, 1, 1, 1, &m) == AM_OK);
    am_cue c = {pcm, 1024, 0, 0, 0, 1, 1, 0};
    CHECK(am_play_generated(m, c, &voice) == AM_INVALID);
    c.loop = 0;
    CHECK(am_play_generated(m, c, &voice) == AM_OK);
    const unsigned sizes[] = {1, 127, 3, 893};
    unsigned at = 0;
    for (unsigned part = 0; part < 4; ++part) {
        unsigned n = sizes[part];
        for (unsigned i = 0; i < n; ++i) pcm[at + i] = (float)(at + i) / 1024;
        CHECK(am_render(m, out + at, n) == AM_OK);
        for (unsigned i = 0; i < n; ++i) CHECK(out[at + i] == pcm[at + i]);
        at += n;
    }
    am_destroy(m);
    return 0;
}

int main(void)
{
    return generated() || lifetime() || loops() || ducking() || order(0) || order(2) || lengths() || reflections();
}
