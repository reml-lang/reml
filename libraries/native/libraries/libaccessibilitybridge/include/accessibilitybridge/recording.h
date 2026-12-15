#ifndef ACCESSIBILITYBRIDGE_RECORDING_H
#define ACCESSIBILITYBRIDGE_RECORDING_H

#include "accessibilitybridge.h"

#ifdef __cplusplus
extern "C" {
#endif

typedef struct ab_recording ab_recording;

/* The recorder takes the bridge's observer slot and records subsequent
 * events. It can outlive a disconnected bridge. */
ab_recording *ab_record(ab_bridge *bridge);
ab_result ab_recording_destroy(ab_recording *recording);
void ab_recording_reset(ab_recording *recording);
/* Events are borrowed until the next notification, reset, or destruction.
 * lost reports an allocation failure during this recording. */
const ab_event *ab_recording_events(const ab_recording *recording, size_t *count, bool *lost);

#ifdef __cplusplus
}
#endif
#endif
