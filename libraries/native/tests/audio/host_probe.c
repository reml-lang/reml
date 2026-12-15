/* 実機を開かず、機器列挙、形式、開始・停止・再開と破棄を調べる。 */
#include <miniaudio.h>
#include <stdatomic.h>
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <time.h>
#endif

typedef struct {
    atomic_uint frames;
    atomic_uint calls;
} counters;

static void render(ma_device *device, void *out, const void *in, ma_uint32 count)
{
    counters *state = device->pUserData;
    (void)in;
    memset(out, 0, sizeof(float) * count * device->playback.channels);
    atomic_fetch_add(&state->frames, count);
    atomic_fetch_add(&state->calls, 1);
}

int main(void)
{
    ma_context context;
    const ma_backend backend = ma_backend_null;
    if (ma_context_init(&backend, 1, NULL, &context) != MA_SUCCESS) return 1;
    int result = 1;
    ma_device_info *outputs = NULL;
    ma_uint32 count = 0;
    if (ma_context_get_devices(&context, &outputs, &count, NULL, NULL) != MA_SUCCESS || !count)
        goto done;
    for (unsigned pass = 0; pass < 2; pass++) {
        counters state = {0};
        ma_device device;
        ma_device_config config = ma_device_config_init(ma_device_type_playback);
        config.playback.pDeviceID = pass ? &outputs[0].id : NULL;
        config.playback.format = ma_format_f32;
        config.playback.channels = 2;
        config.sampleRate = 48000;
        config.periodSizeInFrames = pass ? 127 : 256;
        config.dataCallback = render;
        config.pUserData = &state;
        if (ma_device_init(&context, &config, &device) != MA_SUCCESS) goto done;
        int ok = device.sampleRate == 48000 && device.playback.channels == 2
            && device.playback.format == ma_format_f32;
        for (unsigned i = 0; ok && i < 2; i++) {
            unsigned before = atomic_load(&state.calls);
            if (ma_device_start(&device) != MA_SUCCESS) {
                ok = 0;
                break;
            }
            for (unsigned wait = 0; wait < 200 && atomic_load(&state.calls) < before + 3; wait++)
#ifdef _WIN32
                Sleep(5);
#else
                nanosleep(&(struct timespec){0, 5000000}, NULL);
#endif
            ok = ma_device_stop(&device) == MA_SUCCESS && atomic_load(&state.calls) >= before + 3;
        }
        printf("仮想出力 %u Hz、%u ch、%u 回、%u フレーム\n", device.sampleRate,
               device.playback.channels, atomic_load(&state.calls), atomic_load(&state.frames));
        ma_device_uninit(&device);
        if (!ok) goto done;
    }
    result = 0;
done:
    ma_context_uninit(&context);
    return result;
}
