#ifdef __linux__
#define _POSIX_C_SOURCE 200809L
#include <time.h>
#endif
#include "gamehost.h"
#include "wave.h"
#include <stdio.h>
#include <stdlib.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "音声 %d: %s\n", __LINE__, #x); exit(1); } } while (0)

/* 8 kHz、モノラル16ビットの無音1秒分。 */
static uint8_t wave[16044] = {
    'R','I','F','F',0xa4,0x3e,0,0,'W','A','V','E','f','m','t',' ',
    16,0,0,0,1,0,1,0,0x40,0x1f,0,0,0x80,0x3e,0,0,2,0,16,0,
    'd','a','t','a',0x80,0x3e,0,0
};

static void parse(void)
{
    gh_pcm pcm;
    CHECK(gh_wave(wave, sizeof wave, &pcm));
    CHECK(pcm.data == wave + 44 && pcm.size == 16000 && pcm.rate == 8000);
    for (size_t n = 0; n < sizeof wave; ++n) CHECK(!gh_wave(wave, n, &pcm));
    for (size_t n = 0; n < 44; ++n) {
        wave[n] ^= 0xff;
        CHECK(!gh_wave(wave, sizeof wave, &pcm));
        wave[n] ^= 0xff;
    }
    /* 奇数長の付加情報とデータ。末尾の詰め物はデータに含めない。 */
    const uint8_t mono8[] = {
        'R','I','F','F',48,0,0,0,'W','A','V','E','J','U','N','K',1,0,0,0,7,0,
        'f','m','t',' ',16,0,0,0,1,0,1,0,0x40,0x1f,0,0,0x40,0x1f,0,0,1,0,8,0,
        'd','a','t','a',1,0,0,0,128,0
    };
    CHECK(gh_wave(mono8, sizeof mono8, &pcm));
    CHECK(pcm.bits == 8 && pcm.size == 1 && pcm.data[0] == 128);
}

#ifdef __linux__
/* ファイル出力の試験だけで使う。実際の音声デバイスには送らない。 */
static void render(void)
{
    CHECK(getenv("ALSOFT_DRIVERS") && !strcmp(getenv("ALSOFT_DRIVERS"), "wave"));
    for (size_t i = 0; i < 8000; ++i)
        wave[45 + 2*i] = (i / 4) % 2 ? 32 : 224;
    gh_sound *s = gh_sound_create(wave, sizeof wave);
    CHECK(s);
    memset(wave, 0, sizeof wave);
    const struct timespec delay = {0, 350000000};
    CHECK(gh_sound_play(s));
    CHECK(!nanosleep(&delay, NULL));
    CHECK(gh_sound_pause(s));
    CHECK(!nanosleep(&delay, NULL));
    CHECK(gh_sound_resume(s));
    CHECK(!nanosleep(&delay, NULL));
    gh_sound_release(s);
}
#endif

int main(int argc, char **argv)
{
    parse();
#ifdef __linux__
    if (argc == 2 && !strcmp(argv[1], "render")) {
        render();
        return 0;
    }
#endif
    if (argc == 2 && !strcmp(argv[1], "parse")) return 0;
    CHECK(!gh_sound_create(wave, 43));
    gh_sound *a = gh_sound_create(wave, sizeof wave);
    if (argc == 2 && !strcmp(argv[1], "unavailable")) {
        CHECK(!a);
        return 0;
    }
    CHECK(a);
    gh_sound *b = gh_sound_create(wave, sizeof wave);
    CHECK(b);
    CHECK(!gh_sound_pause(a) && !gh_sound_resume(b));
    CHECK(gh_sound_play(a) && gh_sound_play(b));
    CHECK(gh_sound_pause(a) && !gh_sound_pause(a));
    gh_sound_release(b);
    CHECK(gh_sound_resume(a) && !gh_sound_resume(a));
    gh_sound_release(a);
    a = gh_sound_create(wave, sizeof wave);
    CHECK(a && gh_sound_play(a) && gh_sound_pause(a));
    gh_sound_release(a);
    puts("2音源の同時再生、休止、復帰、解放、再作成を確認");
    return 0;
}
