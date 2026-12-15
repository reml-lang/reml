#include "audiohost.h"
#include <miniaudio.h>
#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

struct ah_host {
    ma_context context;
    ma_device output;
    ma_device_info *devices;
    ma_uint32 count;
    int opened;
    ah_render render;
    ah_capture capture;
    void *user;
    atomic_uint flags;
    atomic_bool running;
    atomic_bool lost;
};

static void process(ma_device *device, void *output, const void *input, ma_uint32 frames)
{
    ah_host *host = device->pUserData;
    if (host->capture) {
        if (atomic_load(&host->running) && !atomic_load(&host->lost))
            host->capture(host->user, input, frames, device->capture.channels);
        return;
    }
    if (!atomic_load(&host->running) || atomic_load(&host->lost)) {
        memset(output, 0, sizeof(float) * frames * device->playback.channels);
        return;
    }
    host->render(host->user, output, frames, device->playback.channels);
}

static void notify(const ma_device_notification *event)
{
    ah_host *host = event->pDevice->pUserData;
    unsigned flag;
    switch (event->type) {
        case ma_device_notification_type_stopped:
            if (!atomic_exchange(&host->running, 0)) return;
            atomic_store(&host->lost, 1);
            flag = AH_EVENT_LOST;
            break;
        case ma_device_notification_type_rerouted: flag = AH_EVENT_ROUTE; break;
        case ma_device_notification_type_interruption_began: flag = AH_EVENT_INTERRUPTED; break;
        case ma_device_notification_type_interruption_ended: flag = AH_EVENT_RESUMED; break;
        default: return;
    }
    /* 収録中の入力が変わったときは、新しい経路の音を取り込まない。 */
    if (host->capture && (flag & (AH_EVENT_ROUTE | AH_EVENT_INTERRUPTED))) {
        atomic_store(&host->lost, 1);
        flag |= AH_EVENT_LOST;
    }
    atomic_fetch_or(&host->flags, flag);
}

ah_result ah_create(ah_provider provider, ah_host **out)
{
    if (!out) return AH_INVALID;
    *out = NULL;
    if (provider != AH_SYSTEM && provider != AH_VIRTUAL) return AH_INVALID;
    ah_host *host = calloc(1, sizeof(*host));
    if (!host) return AH_NO_MEMORY;
    atomic_init(&host->running, 0);
    atomic_init(&host->lost, 0);
    atomic_init(&host->flags, 0);
    const ma_backend backend = ma_backend_null;
    ma_result result = provider == AH_VIRTUAL
        ? ma_context_init(&backend, 1, NULL, &host->context)
        : ma_context_init(NULL, 0, NULL, &host->context);
    if (result != MA_SUCCESS) {
        free(host);
        return AH_NO_DEVICE;
    }
    /* 実出力を要求しているときは無音の提供元への切り替えを拒否する。 */
    if ((provider == AH_SYSTEM && host->context.backend == ma_backend_null) ||
        ma_context_get_devices(&host->context, &host->devices, &host->count, NULL, NULL)
            != MA_SUCCESS) {
        ah_destroy(host);
        return AH_NO_DEVICE;
    }
    *out = host;
    return AH_OK;
}

uint32_t ah_output_count(const ah_host *host) { return host ? host->count : 0; }

const char *ah_output_name(const ah_host *host, uint32_t index)
{
    return index < ah_output_count(host) ? host->devices[index].name : NULL;
}

const char *ah_backend(const ah_host *host)
{
    return host ? ma_get_backend_name(host->context.backend) : NULL;
}

static ah_result open_device(ah_host *host, uint32_t index, ah_format request,
                             ah_render render, ah_capture capture, void *user)
{
    if (!host || (!render && !capture) || !request.channels || request.channels > 2 ||
        (request.sample_rate != 44100 && request.sample_rate != 48000))
        return AH_INVALID;
    if (host->opened) return AH_BUSY;
    ma_device_config config = ma_device_config_init(capture ? ma_device_type_capture : ma_device_type_playback);
    if (capture) {
        ma_device_info *inputs = NULL;
        ma_uint32 count = 0;
        if (ma_context_get_devices(&host->context, &host->devices, &host->count, &inputs, &count)
            != MA_SUCCESS || !count) return AH_NO_DEVICE;
        if (index == AH_DEFAULT) {
            for (index = 0; index < count && !inputs[index].isDefault; ++index) {}
        }
        if (index >= count) return AH_NO_DEVICE;
        config.capture.pDeviceID = &inputs[index].id;
        config.capture.format = ma_format_f32;
        config.capture.channels = request.channels;
        config.wasapi.noAutoStreamRouting = MA_TRUE;
    } else {
        if (!host->count || (index != AH_DEFAULT && index >= host->count)) return AH_NO_DEVICE;
        config.playback.pDeviceID = index == AH_DEFAULT ? NULL : &host->devices[index].id;
        config.playback.format = ma_format_f32;
        config.playback.channels = request.channels;
    }
    config.sampleRate = request.sample_rate;
    config.periodSizeInFrames = request.period_frames;
    config.noFixedSizedCallback = MA_TRUE;
    config.dataCallback = process;
    config.notificationCallback = notify;
    config.pUserData = host;
    host->render = render;
    host->capture = capture;
    host->user = user;
    atomic_store(&host->flags, 0);
    atomic_store(&host->lost, 0);
    ma_result result = ma_device_init(&host->context, &config, &host->output);
    if (result != MA_SUCCESS) {
        host->render = NULL;
        host->capture = NULL;
        host->user = NULL;
        return result == MA_NO_DEVICE ? AH_NO_DEVICE : AH_IO_ERROR;
    }
    host->opened = 1;
    return AH_OK;
}

ah_result ah_open(ah_host *host, uint32_t index, ah_format request, ah_render render, void *user)
{
    return open_device(host, index, request, render, NULL, user);
}

ah_result ah_open_input(ah_host *host, uint32_t index, ah_format request, ah_capture capture, void *user)
{
    return open_device(host, index, request, NULL, capture, user);
}

ah_format ah_format_client(const ah_host *host)
{
    if (!host || !host->opened) return (ah_format){0};
    /* 可変長のコールバックなので固定周期は返さない。 */
    return (ah_format){host->output.sampleRate,
                       host->capture ? host->output.capture.channels : host->output.playback.channels, 0};
}

ah_format ah_format_device(const ah_host *host)
{
    if (!host || !host->opened) return (ah_format){0};
    if (host->capture)
        return (ah_format){host->output.capture.internalSampleRate,
                           host->output.capture.internalChannels,
                           host->output.capture.internalPeriodSizeInFrames};
    return (ah_format){host->output.playback.internalSampleRate,
                       host->output.playback.internalChannels,
                       host->output.playback.internalPeriodSizeInFrames};
}

ah_result ah_start(ah_host *host)
{
    if (!host || !host->opened) return AH_INVALID;
    if (atomic_load(&host->lost)) return AH_LOST;
    if (atomic_exchange(&host->running, 1)) return AH_BUSY;
    if (ma_device_start(&host->output) == MA_SUCCESS) return AH_OK;
    atomic_store(&host->running, 0);
    return AH_IO_ERROR;
}

ah_result ah_stop(ah_host *host)
{
    if (!host || !host->opened) return AH_INVALID;
    if (!atomic_exchange(&host->running, 0)) return atomic_load(&host->lost) ? AH_LOST : AH_OK;
    if (ma_device_stop(&host->output) == MA_SUCCESS) return AH_OK;
    atomic_store(&host->lost, 1);
    return AH_IO_ERROR;
}

uint32_t ah_take_events(ah_host *host)
{
    return host ? atomic_exchange(&host->flags, 0) : 0;
}

void ah_close(ah_host *host)
{
    if (!host || !host->opened) return;
    atomic_store(&host->running, 0);
    ma_device_uninit(&host->output);
    host->opened = 0;
    host->render = NULL;
    host->capture = NULL;
    host->user = NULL;
}

void ah_destroy(ah_host *host)
{
    if (!host) return;
    ah_close(host);
    ma_context_uninit(&host->context);
    free(host);
}
