/* 実際の抜き差しを伴わずに停止通知と機器なしを再現する。 */
#include "../audiohost.c"
#include <stdio.h>
#ifdef _WIN32
#include <windows.h>
#else
#include <time.h>
#endif

#define CHECK(condition) do { if (!(condition)) { \
    fprintf(stderr, "%d 行目の検査に失敗 %s\n", __LINE__, #condition); return 1; \
} } while (0)

static void silence(void *user, float *out, uint32_t count, uint32_t channels)
{
    atomic_uint *frames = user;
    memset(out, 0, sizeof(float) * count * channels);
    atomic_fetch_add(frames, count);
}

static void capture(void *context, const float *input, uint32_t frames, uint32_t channels)
{
    if (input && channels == 1) atomic_fetch_add((atomic_uint *)context, frames);
}

static int wait_frames(atomic_uint *frames)
{
    unsigned start = atomic_load(frames);
    for (unsigned i = 0; i < 200; i++) {
        if (atomic_load(frames) > start) return 1;
#ifdef _WIN32
        Sleep(5);
#else
        nanosleep(&(struct timespec){0, 5000000}, NULL);
#endif
    }
    return 0;
}

int main(int argc, char **argv)
{
    int system = argc == 2 && !strcmp(argv[1], "--system-silence");
    CHECK(system || argc == 1);
    ah_host *host = NULL;
    atomic_uint frames = 0;
    CHECK(ah_create(system ? AH_SYSTEM : AH_VIRTUAL, &host) == AH_OK);
    CHECK(ah_output_count(host) && ah_output_name(host, 0));
    CHECK(!ah_output_name(host, ah_output_count(host)));
    ah_format request = {48000, 2, 127};
    if (!system) {
        unsigned actual = host->count;
        host->count = 0;
        CHECK(ah_open(host, AH_DEFAULT, request, silence, &frames) == AH_NO_DEVICE);
        host->count = actual;
        CHECK(ah_open(host, actual, request, silence, &frames) == AH_NO_DEVICE);
    }
    CHECK(ah_open(host, AH_DEFAULT, request, silence, &frames) == AH_OK);
    CHECK(ah_format_client(host).sample_rate == 48000 && ah_format_client(host).channels == 2);
    ah_format device = ah_format_device(host);
    CHECK(device.sample_rate && device.channels);
    printf("%s 機器 %u Hz、%u ch、周期 %u\n", ah_backend(host), device.sample_rate,
           device.channels, device.period_frames);
    CHECK(ah_start(host) == AH_OK && wait_frames(&frames));
    CHECK(ah_start(host) == AH_BUSY);
    CHECK(ah_stop(host) == AH_OK);
    CHECK(!(ah_take_events(host) & AH_EVENT_LOST));
    CHECK(ah_start(host) == AH_OK && wait_frames(&frames));
    if (!system) {
        ma_device_notification notice = {0};
        notice.pDevice = &host->output;
        notice.type = ma_device_notification_type_stopped;
        notify(&notice);
        CHECK(ah_take_events(host) == AH_EVENT_LOST);
        CHECK(!ah_take_events(host));
        CHECK(ah_start(host) == AH_LOST);
        ah_close(host);
        request.sample_rate = 44100;
        request.channels = 1;
        CHECK(ah_open(host, 0, request, silence, &frames) == AH_OK);
        CHECK(ah_start(host) == AH_OK && wait_frames(&frames));
    }
    ah_close(host);
    ah_close(host);
    CHECK(ah_start(host) == AH_INVALID);
    if (!system) {
        request = (ah_format){48000, 1, 127};
        CHECK(ah_open_input(host, AH_DEFAULT, request, capture, &frames) == AH_OK);
        CHECK(ah_format_client(host).channels == 1 && ah_format_device(host).sample_rate);
        CHECK(ah_start(host) == AH_OK && wait_frames(&frames));
        ma_device_notification route = {0};
        route.pDevice = &host->output;
        route.type = ma_device_notification_type_rerouted;
        notify(&route);
        CHECK(ah_take_events(host) == (AH_EVENT_LOST | AH_EVENT_ROUTE));
        CHECK(ah_stop(host) == AH_OK);
        CHECK(ah_start(host) == AH_LOST);
        ah_close(host);
    }
    ah_destroy(host);
    return 0;
}
