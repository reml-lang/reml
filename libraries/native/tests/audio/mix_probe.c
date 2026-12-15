/* S1.2。固定の試験入力だけを扱い、候補エンジンの出力と期待 PCM を比較する。 */
#include <miniaudio.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

enum { frames = 320, channels = 2, voices = 8 };

/* 準備・破棄時の割り当てと処理中の割り当てを分ける。 */
static void *track_malloc(size_t size, void *user)
{
    ++*(unsigned *)user;
    return malloc(size);
}

static void *track_realloc(void *data, size_t size, void *user)
{
    ++*(unsigned *)user;
    return realloc(data, size);
}

static void track_free(void *data, void *user)
{
    ++*(unsigned *)user;
    free(data);
}

static clock_t render_ticks;
static unsigned read_calls;

typedef struct {
    float data[8];
    ma_audio_buffer_ref buffer;
    ma_sound sound;
} slot;

/* fixtures.rs の44バイトヘッダー付き PCM だけを読む。 */
static int read_input(const char *name, float *samples, size_t max_frames)
{
    char path[128];
    snprintf(path, sizeof(path), "%s.wav", name);
    FILE *f = fopen(path, "rb");
    if (!f) return 0;
    unsigned char header[44];
    int n = 0;
    if (fread(header, 1, 44, f) == 44 && memcmp(header, "RIFF", 4) == 0 &&
        header[22] == channels && header[34] == 16) {
        for (; n < (int)max_frames * channels; n++) {
            int lo = fgetc(f);
            if (lo == EOF) break;
            int hi = fgetc(f);
            if (hi == EOF) { n = 0; break; }
            samples[n] = (float)(lo + 256 * (hi < 128 ? hi : hi - 256)) / 32768;
        }
        if (fgetc(f) != EOF) n = 0;
    }
    fclose(f);
    return n % channels ? 0 : n / channels;
}

static int prepare(ma_engine *engine, slot *voice, const char *clip, int start,
                   const char *stop, int repeat, int cancel, int fade)
{
    int n = read_input(clip, voice->data, 4);
    if (!n || ma_audio_buffer_ref_init(ma_format_f32, channels, voice->data, n,
                                       &voice->buffer) != MA_SUCCESS) return 0;
    voice->buffer.sampleRate = 48000;
    if (ma_sound_init_from_data_source(engine, &voice->buffer,
        MA_SOUND_FLAG_NO_SPATIALIZATION | MA_SOUND_FLAG_NO_PITCH, NULL, &voice->sound) != MA_SUCCESS) {
        ma_audio_buffer_ref_uninit(&voice->buffer);
        return 0;
    }
    ma_sound_set_looping(&voice->sound, repeat);
    ma_sound_set_start_time_in_pcm_frames(&voice->sound, start);
    if (strcmp(stop, "-")) ma_sound_set_stop_time_in_pcm_frames(&voice->sound, atoi(stop));
    if (fade) ma_sound_set_fade_in_pcm_frames(&voice->sound, 1, 0, fade);
    if (ma_sound_start(&voice->sound) == MA_SUCCESS &&
        (!cancel || ma_sound_stop(&voice->sound) == MA_SUCCESS)) return 1;
    ma_sound_uninit(&voice->sound);
    ma_audio_buffer_ref_uninit(&voice->buffer);
    return 0;
}

static int compare(const char *name, unsigned block)
{
    char path[80];
    snprintf(path, sizeof(path), "expected-%s", name);
    float expected[frames * channels], actual[frames * channels];
    if (read_input(path, expected, frames) != frames) return 2;
    ma_engine engine;
    ma_engine_config config = ma_engine_config_init();
    unsigned memory_calls = 0;
    config.allocationCallbacks.pUserData = &memory_calls;
    config.allocationCallbacks.onMalloc = track_malloc;
    config.allocationCallbacks.onRealloc = track_realloc;
    config.allocationCallbacks.onFree = track_free;
    config.noDevice = MA_TRUE;
    config.channels = channels;
    config.sampleRate = 48000;
    if (ma_engine_init(&config, &engine) != MA_SUCCESS) return 2;
    slot slots[voices];
    int used = 0, status = 2;
    FILE *commands = fopen("commands.csv", "r");
    char row[128], label[24], clip[24], stop[12];
    if (!commands || !fgets(row, sizeof(row), commands)) goto done;
    while (fgets(row, sizeof(row), commands)) {
        int id, start, repeat, cancel, fade;
        if (sscanf(row, "%23[^,],%d,%23[^,],%d,%11[^,],%d,%d,%d",
                   label, &id, clip, &start, stop, &repeat, &cancel, &fade) != 8) goto done;
        if (strcmp(name, label)) continue;
        if (id != used || used >= voices || !prepare(&engine, &slots[used], clip, start,
                                                     stop, repeat, cancel, fade)) goto done;
        used++;
    }
    if (!used || ferror(commands) || !memory_calls) goto done;
    unsigned prepared = memory_calls;
    unsigned pass = 0;
    for (unsigned first = 0; first < frames;) {
        static const unsigned sizes[] = {1, 63, 129, 7};
        unsigned count = block ? block : sizes[pass++ % 4];
        if (count > frames - first) count = frames - first;
        ma_uint64 read = 0;
        clock_t begin = clock();
        ma_result result = ma_engine_read_pcm_frames(&engine, actual + first * channels, count, &read);
        render_ticks += clock() - begin;
        read_calls++;
        if (result != MA_SUCCESS || read != count) goto done;
        first += count;
    }
    status = 0;
    if (memory_calls != prepared) {
        printf("%s 処理中の割り当て・解放 %u 回\n", name, memory_calls - prepared);
        status = 1;
    }
    for (unsigned i = 0; i < frames * channels; i++) {
        /* すべて2のべき乗の分数。重ね合わせの1.5は整数出力でのみ制限する。 */
        float want = !strcmp(name, "overlap") && i / channels == 127 ? 1.5f : expected[i];
        if (!isfinite(actual[i]) || actual[i] != want) {
            printf("%s 分割%u 位置%u ch%u 期待%g 実測%g\n",
                   name, block, i / channels, i % channels, want, actual[i]);
            status = 1;
            break;
        }
    }
done:
    if (commands) fclose(commands);
    while (used) {
        slot *v = &slots[--used];
        ma_sound_uninit(&v->sound);
        ma_audio_buffer_ref_uninit(&v->buffer);
    }
    ma_engine_uninit(&engine);
    return status;
}

int main(void)
{
    const char *names[] = {"edges", "gate", "overlap", "loop", "fade"};
    const unsigned blocks[] = {frames, 64, 127, 128, 256, 0};
    unsigned failures = 0;
    for (size_t i = 0; i < sizeof(names) / sizeof(*names); i++) {
        for (size_t j = 0; j < sizeof(blocks) / sizeof(*blocks); j++) {
            int result = compare(names[i], blocks[j]);
            if (result == 2) {
                fprintf(stderr, "%s 分割%u の比較を実行できません\n", names[i], blocks[j]);
                return result;
            }
            failures += result;
        }
    }
    printf("読取り %u 回、合計 CPU 時間 %.3f ms、30件中の不一致 %u 件\n",
           read_calls, 1000.0 * render_ticks / CLOCKS_PER_SEC, failures);
    return failures != 0;
}
