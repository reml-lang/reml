/* Windows の PCM 再生。WHDR_INQUEUE の間はデータもヘッダーも移動しない。 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <mmsystem.h>
#include <stdlib.h>
#include "gamehost.h"
#include "wave.h"

struct gh_sound {
    HWAVEOUT output;
    WAVEHDR header;
    DWORD owner;
    bool paused;
    uint8_t samples[];
};

gh_sound *gh_sound_create(const uint8_t *bytes, size_t count)
{
    gh_pcm pcm;
    if (!gh_wave(bytes, count, &pcm)) return NULL;
    gh_sound *s = calloc(1, sizeof(*s) + pcm.size);
    if (!s) return NULL;
    s->owner = GetCurrentThreadId();
    const WORD stride = (WORD)(pcm.channels * pcm.bits / 8);
    const WAVEFORMATEX format = {
        WAVE_FORMAT_PCM, pcm.channels, pcm.rate, pcm.rate * stride, stride, pcm.bits, 0
    };
    if (waveOutOpen(&s->output, WAVE_MAPPER, &format, 0, 0, CALLBACK_NULL) != MMSYSERR_NOERROR) {
        free(s);
        return NULL;
    }
    memcpy(s->samples, pcm.data, pcm.size);
    s->header.lpData = (LPSTR)s->samples;
    s->header.dwBufferLength = pcm.size;
    if (waveOutPrepareHeader(s->output, &s->header, sizeof(s->header)) != MMSYSERR_NOERROR) {
        waveOutClose(s->output);
        free(s);
        return NULL;
    }
    return s;
}

static bool owner(const gh_sound *s)
{
    return s && s->owner == GetCurrentThreadId();
}

bool gh_sound_play(gh_sound *s)
{
    if (!owner(s)) return false;
    if ((s->header.dwFlags & WHDR_INQUEUE) && waveOutReset(s->output) != MMSYSERR_NOERROR)
        return false;
    s->paused = false;
    return waveOutWrite(s->output, &s->header, sizeof(s->header)) == MMSYSERR_NOERROR;
}

bool gh_sound_pause(gh_sound *s)
{
    if (!owner(s) || s->paused || !(s->header.dwFlags & WHDR_INQUEUE)) return false;
    if (waveOutPause(s->output) != MMSYSERR_NOERROR) return false;
    s->paused = true;
    return true;
}

bool gh_sound_resume(gh_sound *s)
{
    if (!owner(s) || !s->paused) return false;
    if (waveOutRestart(s->output) != MMSYSERR_NOERROR) return false;
    s->paused = false;
    return true;
}

void gh_sound_release(gh_sound *s)
{
    if (!owner(s)) return;
    waveOutReset(s->output);
    /* OS がまだ保持しているバッファを解放しない。 */
    if (waveOutUnprepareHeader(s->output, &s->header, sizeof(s->header)) == WAVERR_STILLPLAYING)
        return;
    waveOutClose(s->output);
    free(s);
}
