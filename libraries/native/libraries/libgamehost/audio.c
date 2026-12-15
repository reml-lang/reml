/* Linux のゲーム用音声。音源を最初に作る時だけ OpenAL Soft を開く。 */
#define _GNU_SOURCE
#include "gamehost.h"
#ifdef GH_OPENAL
#include "wave.h"
#include <AL/al.h>
#include <AL/alc.h>
#include <dlfcn.h>
#include <stdlib.h>
#include <sys/syscall.h>
#include <unistd.h>

struct gh_sound {
    ALuint buffer, source;
};

/* 主スレッドだけが操作する。複数の音源で一つの出力を共有する。 */
static struct {
    void *lib;
    ALCdevice *device;
    ALCcontext *context;
    unsigned users;
    LPALCOPENDEVICE open;
    LPALCCLOSEDEVICE close;
    LPALCCREATECONTEXT create;
    LPALCDESTROYCONTEXT destroy;
    ALCboolean (ALC_APIENTRY *set_thread)(ALCcontext *);
    ALCcontext *(ALC_APIENTRY *get_thread)(void);
    LPALGENBUFFERS buffers;
    LPALDELETEBUFFERS delete_buffers;
    LPALBUFFERDATA data;
    LPALGENSOURCES sources;
    LPALDELETESOURCES delete_sources;
    LPALSOURCEI source;
    LPALGETSOURCEI state;
    LPALSOURCEPLAY play;
    LPALSOURCEPAUSE pause;
    LPALSOURCESTOP stop;
    LPALGETERROR error;
} mixer;

static bool main_thread(void)
{
    return syscall(SYS_gettid) == getpid();
}

static void shutdown_mixer(void)
{
    if (mixer.context) mixer.destroy(mixer.context);
    if (mixer.device) mixer.close(mixer.device);
    if (mixer.lib) dlclose(mixer.lib);
    memset(&mixer, 0, sizeof(mixer));
}

static bool open_mixer(void)
{
    if (mixer.users) return true;
    mixer.lib = dlopen("libopenal.so.1", RTLD_NOW | RTLD_LOCAL);
    if (!mixer.lib) return false;
#define LOAD(field, name) do { \
    void *address = dlsym(mixer.lib, #name); \
    if (!address) goto fail; \
    _Static_assert(sizeof(mixer.field) == sizeof(address), "関数ポインタの大きさ"); \
    memcpy(&mixer.field, &address, sizeof(address)); \
} while (0)
    LOAD(open, alcOpenDevice);
    LOAD(close, alcCloseDevice);
    LOAD(create, alcCreateContext);
    LOAD(destroy, alcDestroyContext);
    LOAD(set_thread, alcSetThreadContext);
    LOAD(get_thread, alcGetThreadContext);
    LOAD(buffers, alGenBuffers);
    LOAD(delete_buffers, alDeleteBuffers);
    LOAD(data, alBufferData);
    LOAD(sources, alGenSources);
    LOAD(delete_sources, alDeleteSources);
    LOAD(source, alSourcei);
    LOAD(state, alGetSourcei);
    LOAD(play, alSourcePlay);
    LOAD(pause, alSourcePause);
    LOAD(stop, alSourceStop);
    LOAD(error, alGetError);
#undef LOAD
    mixer.device = mixer.open(NULL);
    if (!mixer.device) goto fail;
    mixer.context = mixer.create(mixer.device, NULL);
    if (mixer.context) return true;
fail:
    shutdown_mixer();
    return false;
}

/* 埋め込み元のスレッド固有のコンテキストを呼び出しごとに復元する。 */
static bool enter(ALCcontext **previous)
{
    *previous = mixer.get_thread();
    return mixer.set_thread(mixer.context) == ALC_TRUE;
}

static void leave(ALCcontext *previous)
{
    if (!mixer.set_thread(previous)) mixer.set_thread(NULL);
}

static void dispose(gh_sound *s)
{
    if (s->source) {
        mixer.stop(s->source);
        mixer.delete_sources(1, &s->source);
    }
    if (s->buffer) mixer.delete_buffers(1, &s->buffer);
    mixer.error();
}

gh_sound *gh_sound_create(const uint8_t *bytes, size_t count)
{
    gh_pcm pcm;
    if (!main_thread() || !gh_wave(bytes, count, &pcm)) return NULL;
    gh_sound *s = calloc(1, sizeof(*s));
    if (!s) return NULL;
    ALCcontext *previous;
    if (open_mixer() && enter(&previous)) {
        ALenum format = pcm.channels == 1
            ? (pcm.bits == 16 ? AL_FORMAT_MONO16 : AL_FORMAT_MONO8)
            : (pcm.bits == 16 ? AL_FORMAT_STEREO16 : AL_FORMAT_STEREO8);
        mixer.buffers(1, &s->buffer);
        mixer.data(s->buffer, format, pcm.data, (ALsizei)pcm.size, (ALsizei)pcm.rate);
        mixer.sources(1, &s->source);
        mixer.source(s->source, AL_BUFFER, (ALint)s->buffer);
        if (mixer.error() == AL_NO_ERROR) {
            ++mixer.users;
            leave(previous);
            return s;
        }
        dispose(s);
        leave(previous);
    }
    if (!mixer.users) shutdown_mixer();
    free(s);
    return NULL;
}

static bool control(gh_sound *s, ALenum required, void (AL_APIENTRY *apply)(ALuint))
{
    ALCcontext *previous;
    if (!s || !main_thread() || !enter(&previous)) return false;
    ALint state = 0;
    mixer.state(s->source, AL_SOURCE_STATE, &state);
    bool ok = mixer.error() == AL_NO_ERROR && (!required || state == required);
    if (ok) {
        apply(s->source);
        ok = mixer.error() == AL_NO_ERROR;
    }
    leave(previous);
    return ok;
}

bool gh_sound_play(gh_sound *s) { return control(s, 0, mixer.play); }
bool gh_sound_pause(gh_sound *s) { return control(s, AL_PLAYING, mixer.pause); }
bool gh_sound_resume(gh_sound *s) { return control(s, AL_PAUSED, mixer.play); }

void gh_sound_release(gh_sound *s)
{
    if (!s || !main_thread()) return;
    ALCcontext *previous;
    if (enter(&previous)) {
        dispose(s);
        leave(previous);
    }
    free(s);
    if (!--mixer.users) shutdown_mixer();
}
#else
/* 音声用ヘッダーのない構成でも Wayland の窓と表示通知は使用可能。 */
gh_sound *gh_sound_create(const uint8_t *bytes, size_t count)
{
    (void)bytes;
    (void)count;
    return NULL;
}
void gh_sound_release(gh_sound *s) { (void)s; }
bool gh_sound_play(gh_sound *s) { (void)s; return false; }
bool gh_sound_pause(gh_sound *s) { (void)s; return false; }
bool gh_sound_resume(gh_sound *s) { (void)s; return false; }
#endif
