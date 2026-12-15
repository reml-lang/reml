#include <accessibilitybridge/recording.h>
#include <stdlib.h>
#include <string.h>

struct ab_recording {
    ab_bridge *bridge;
    ab_event *events;
    size_t count, capacity;
    bool lost;
};

static bool append(ab_recording *recording, const ab_event *events, size_t count)
{
    const size_t limit = SIZE_MAX / sizeof(*events);
    if (count > limit - recording->count) return false;
    const size_t needed = recording->count + count;
    if (needed > recording->capacity) {
        size_t capacity = recording->capacity && recording->capacity <= limit / 2 ? recording->capacity * 2 : needed;
        if (capacity < needed) capacity = needed;
        ab_event *updated = realloc(recording->events, capacity * sizeof(*events));
        if (!updated) return false;
        recording->events = updated;
        recording->capacity = capacity;
    }
    memcpy(recording->events + recording->count, events, count * sizeof(*events));
    recording->count = needed;
    return true;
}

static void update(void *context, const ab_event *events, size_t count)
{
    ab_recording *recording = context;
    if (count && events[0].changes & AB_DISCONNECTED) recording->bridge = NULL;
    if (count && !append(recording, events, count)) recording->lost = true;
}

ab_recording *ab_record(ab_bridge *bridge)
{
    ab_recording *recording = calloc(1, sizeof(*recording));
    if (!recording) return NULL;
    recording->bridge = bridge;
    if (ab_observe(bridge, update, recording) != AB_OK) {
        free(recording);
        return NULL;
    }
    return recording;
}

ab_result ab_recording_destroy(ab_recording *recording)
{
    if (!recording) return AB_OK;
    if (recording->bridge) {
        const ab_result result = ab_unobserve(recording->bridge, recording);
        if (result != AB_OK) return result;
    }
    free(recording->events);
    free(recording);
    return AB_OK;
}

void ab_recording_reset(ab_recording *recording)
{
    if (!recording) return;
    recording->count = 0;
    recording->lost = false;
}

const ab_event *ab_recording_events(const ab_recording *recording, size_t *count, bool *lost)
{
    if (count) *count = recording ? recording->count : 0;
    if (lost) *lost = recording && recording->lost;
    return recording ? recording->events : NULL;
}
