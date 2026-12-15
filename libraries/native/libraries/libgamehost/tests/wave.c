#include <gamehost.h>
#include <wave.h>

int main(void)
{
    /* 音声出力機器を使わず、8 kHz・モノラル・16 bit の1標本を読む。 */
    uint8_t wav[] = {
        'R','I','F','F', 38,0,0,0, 'W','A','V','E',
        'f','m','t',' ', 16,0,0,0, 1,0, 1,0, 0x40,0x1f,0,0,
        0x80,0x3e,0,0, 2,0, 16,0,
        'd','a','t','a', 2,0,0,0, 0,0
    };
    gh_pcm pcm;
    if (!gh_wave(wav, sizeof wav, &pcm) || pcm.rate != 8000 || pcm.channels != 1
        || pcm.bits != 16 || pcm.size != 2 || pcm.data != wav + 44) return 1;
    wav[40] = 4;
    if (gh_wave(wav, sizeof wav, &pcm)) return 1;
    return gh_sound_create(NULL, 0) != NULL;
}
