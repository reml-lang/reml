/* Rust で生成した基準と公開 C API の全フレーム・全通知を照合する。 */
#include "audiomix.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { frames = 320, voices = 8, size = 44 + 4 * frames };
#define CHECK(x) do { if (!(x)) { fprintf(stderr, "%d: %s\n", __LINE__, #x); exit(1); } } while (0)

static size_t load(const char *name, uint8_t *bytes)
{
    char path[96];
    snprintf(path, sizeof(path), "%s.wav", name);
    FILE *f = fopen(path, "rb");
    CHECK(f);
    size_t n = fread(bytes, 1, size, f);
    CHECK(fgetc(f) == EOF && !ferror(f) && fclose(f) == 0);
    return n;
}

static void roundtrip(void)
{
    uint8_t bytes[size], out[size];
    float data[2 * frames];
    am_format fmt;
    CHECK(am_wav_info(bytes, load("truncated", bytes), &fmt) == AM_TRUNCATED);
    CHECK(am_wav_info(bytes, load("oversize", bytes), &fmt) == AM_MALFORMED);
    for (int i = 0; i < 4; ++i) {
        unsigned rate = i < 2 ? 44100 : 48000, channels = 1 + i % 2;
        char name[64];
        snprintf(name, sizeof(name), "edges-%u-%u", rate, channels);
        size_t n = load(name, bytes);
        CHECK(am_wav_info(bytes, n, &fmt) == AM_OK && fmt.frames == frames &&
              fmt.channels == channels && fmt.rate == rate);
        CHECK(am_wav_read(bytes, n, data, frames * channels) == AM_OK);
        uint64_t clipped;
        CHECK(am_wav_write(fmt, data, out, n, &clipped) == AM_OK && !clipped);
        CHECK(!memcmp(bytes, out, n));
        snprintf(name, sizeof(name), "roundtrip-%u-%u.wav", rate, channels);
        FILE *file = fopen(name, "wb");
        CHECK(file && fwrite(out, 1, n, file) == n && !fclose(file));
    }
}

static void compare(const char *name, unsigned block)
{
    uint8_t bytes[size], expected[size], actual[size];
    float pcm[voices][8], output[2 * frames];
    am_mixer *mix;
    CHECK(am_create(48000, 2, voices, 1, &mix) == AM_OK);
    char row[160], label[32], clip[32], stop[20];
    FILE *csv = fopen("commands.csv", "r");
    CHECK(csv && fgets(row, sizeof(row), csv));
    unsigned used = 0;
    while (fgets(row, sizeof(row), csv)) {
        unsigned id, start, loop, cancel, fade;
        CHECK(sscanf(row, "%31[^,],%u,%31[^,],%u,%19[^,],%u,%u,%u",
                     label, &id, clip, &start, stop, &loop, &cancel, &fade) == 8);
        if (strcmp(name, label)) continue;
        CHECK(id == used && id < voices);
        size_t n = load(clip, bytes);
        am_format f;
        CHECK(am_wav_info(bytes, n, &f) == AM_OK && f.rate == 48000 && f.channels == 2);
        CHECK(am_wav_read(bytes, n, pcm[id], 8) == AM_OK);
        am_voice v;
        am_cue c = {pcm[id], f.frames, start, fade, 0, loop, 1, 0};
        CHECK(am_play(mix, c, &v) == AM_OK && v.slot == id);
        if (cancel) CHECK(am_stop(mix, v, 0) == AM_OK);
        else if (strcmp(stop, "-")) CHECK(am_stop(mix, v, strtoul(stop, NULL, 10)) == AM_OK);
        ++used;
    }
    CHECK(used && !ferror(csv) && !fclose(csv));
    uint64_t clipped;
    if (block == frames) {
        CHECK(am_render_wav(mix, frames, output, 2*frames, actual, size-1, &clipped) == AM_CAPACITY);
        CHECK(am_position(mix) == 0);
        CHECK(am_render_wav(mix, frames, output, 2*frames, actual, size, &clipped) == AM_OK);
    } else {
        for (unsigned t = 0, i = 0; t < frames;) {
            const unsigned sizes[] = {1, 63, 129, 7};
            unsigned n = block ? block : sizes[i++ % 4];
            if (n > frames - t) n = frames - t;
            CHECK(am_render(mix, output + 2*t, n) == AM_OK);
            t += n;
        }
        CHECK(am_wav_write((am_format){48000,2,frames}, output, actual, size, &clipped) == AM_OK);
    }
    snprintf(row, sizeof(row), "expected-%s", name);
    CHECK(load(row, expected) == size);
    CHECK(!memcmp(actual, expected, size));
    CHECK(clipped == (strcmp(name, "overlap") ? 0 : 2));
    for (unsigned i = 0; i < frames * 2; ++i) {
        int v = expected[44+2*i] + 256 * expected[45+2*i];
        float want = !strcmp(name, "overlap") && i / 2 == 127 ? 1.5f :
                     (v >= 32768 ? v - 65536 : v) / 32768.0f;
        CHECK(output[i] == want);
    }
    CHECK(am_position(mix) == frames);
    csv = fopen("events.csv", "r");
    CHECK(csv && fgets(row, sizeof(row), csv));
    am_event event;
    const char *kind[] = {"start", "end", "stop", "cancel"};
    while (fgets(row, sizeof(row), csv)) {
        unsigned id, frame;
        char action[16];
        CHECK(sscanf(row, "%31[^,],%u,%u,%15s", label, &id, &frame, action) == 4);
        if (strcmp(name, label)) continue;
        CHECK(am_poll(mix, &event) && event.voice.slot == id && event.frame == frame);
        CHECK(event.kind <= AM_CANCEL && !strcmp(kind[event.kind], action));
    }
    CHECK(!ferror(csv) && !fclose(csv) && !am_poll(mix, &event));
    am_destroy(mix);
}

int main(void)
{
    roundtrip();
    const char *cases[] = {"edges", "gate", "overlap", "loop", "fade"};
    const unsigned blocks[] = {frames, 64, 127, 128, 256, 0};
    for (unsigned i = 0; i < 5; ++i)
        for (unsigned j = 0; j < 6; ++j) compare(cases[i], blocks[j]);
    puts("4形式の往復、30件の全標本・通知が一致");
    return 0;
}
