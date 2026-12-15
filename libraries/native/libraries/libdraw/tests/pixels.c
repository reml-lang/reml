#include <draw/draw.h>
#include <string.h>

int main(void)
{
    uint8_t pixels[12] = {0};
    const uint8_t expected[12] = {0x11, 0x22, 0x44, 0xff, 0x11, 0x22, 0x44, 0xff};
    dr_context *draw = dr_create(NULL);
    if (!draw) return 1;
    /* 2画素の行末にある余白は変更しない。 */
    bool ok = !dr_begin(draw, pixels, 2, 1, 7, 0, 0, 1)
           && dr_begin(draw, pixels, 2, 1, sizeof pixels, 0, 0, 1);
    if (ok) {
        dr_fill(draw, 0, 0, 2, 1, 0xff112244);
        dr_end(draw);
    }
    dr_destroy(draw);
    return !ok || memcmp(pixels, expected, sizeof pixels) != 0;
}
