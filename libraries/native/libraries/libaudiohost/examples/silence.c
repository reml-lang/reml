#include "audiohost.h"
#include <stddef.h>

static void silence(void *user, float *output, uint32_t frames, uint32_t channels)
{
    (void)user;
    for (size_t i = 0; i < (size_t)frames * channels; ++i) output[i] = 0.0f;
}

int main(void)
{
    ah_host *host;
    if (ah_create(AH_VIRTUAL, &host) != AH_OK) return 1;
    const ah_format format = {48000, 2, 480};
    ah_result status = ah_open(host, AH_DEFAULT, format, silence, NULL);
    if (status == AH_OK) status = ah_start(host);
    if (status == AH_OK) status = ah_stop(host);
    ah_destroy(host);
    return status == AH_OK ? 0 : 2;
}
