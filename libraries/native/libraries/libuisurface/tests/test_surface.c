#include <uisurface/uisurface.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "line %d: %s\n", __LINE__, #x); exit(1); } } while (0)

static void projection(uisurface *s, double scale, uint32_t extent)
{
    CHECK(uisurface_resize(s, 4, 4, scale) == UISURFACE_OK);
    const uisurface_metrics m = uisurface_get_metrics(s);
    CHECK(m.pixel_width == extent && m.pixel_height == extent);
    const uisurface_rect corners[] = {{-1, -1, 2, 2}, {3, -1, 2, 2}, {-1, 3, 2, 2}, {3, 3, 2, 2}};
    for (unsigned i = 0; i < 4; ++i) {
        uisurface_pixels out;
        CHECK(uisurface_project(s, corners[i], &out) == UISURFACE_OK);
        CHECK(out.x == ((i & 1) ? (uint32_t)floor(3 * scale) : 0));
        CHECK(out.y == ((i & 2) ? (uint32_t)floor(3 * scale) : 0));
        CHECK(out.width == ((i & 1) ? extent - out.x : (uint32_t)ceil(scale)));
        CHECK(out.height == ((i & 2) ? extent - out.y : (uint32_t)ceil(scale)));
    }
    uisurface_pixels out;
    CHECK(uisurface_project(s, (uisurface_rect){-2, 0, 1, 4}, &out) == UISURFACE_OK && !out.width);
    CHECK(uisurface_project(s, (uisurface_rect){4, 1, 1, 2}, &out) == UISURFACE_OK && !out.width);
    CHECK(uisurface_project(s, (uisurface_rect){NAN, 1, 1, 2}, &out) == UISURFACE_INVALID_ARGUMENT);
}

int main(void)
{
    uisurface *s = uisurface_create();
    CHECK(s);
    projection(s, 1, 4);
    projection(s, 1.25, 5);
    projection(s, 2, 8);
    CHECK(uisurface_resize(s, 4, 4, 1) == UISURFACE_OK);
    const uint64_t revision = uisurface_get_metrics(s).generation;
    uisurface_pixels damage;
    CHECK(uisurface_take_damage(s, &damage) && damage.width == 4 && damage.height == 4);
    CHECK(!uisurface_take_damage(s, &damage));

    uint8_t original[76] = {0};
    for (size_t row = 0; row < 4; ++row) for (size_t column = 0; column < 4; ++column) {
        uint8_t *pixel = original + row * 20 + column * 4;
        pixel[0] = (uint8_t)(row + 1);
        pixel[1] = (uint8_t)(column + 1);
        pixel[3] = 255;
    }
    CHECK(uisurface_update(s, revision, NULL, original, 20, sizeof(original)) == UISURFACE_OK);
    memset(original, 0, sizeof(original));
    uisurface_image image;
    CHECK(uisurface_get_image(s, &image) && image.stride == 16 && image.size == 64);
    CHECK(image.rgba[0] == 1 && image.rgba[12 + 1] == 4 && image.rgba[48] == 4);
    CHECK(uisurface_take_damage(s, &damage));

    const uisurface_rect partial = {1, 1, 2, 2};
    const uint8_t sample[] = {64, 32, 16, 128, 64, 32, 16, 128, 7, 7, 7, 7,
                              64, 32, 16, 128, 64, 32, 16, 128};
    CHECK(uisurface_update(s, revision, &partial, sample, 12, sizeof(sample)) == UISURFACE_OK);
    CHECK(uisurface_update(s, revision, &(uisurface_rect){2, 2, 2, 2}, sample, 12, sizeof(sample)) == UISURFACE_OK);
    CHECK(uisurface_take_damage(s, &damage) && damage.x == 1 && damage.y == 1 && damage.width == 3 && damage.height == 3);
    CHECK(!uisurface_take_damage(s, &damage));
    CHECK(uisurface_get_image(s, &image));
    CHECK(memcmp(image.rgba + 20, sample, 4) == 0 && memcmp(image.rgba + 60, sample, 4) == 0);
    CHECK(image.rgba[0] == 1 && image.rgba[1] == 1 && image.rgba[3] == 255);
    uint8_t saved[64];
    memcpy(saved, image.rgba, sizeof(saved));
    CHECK(uisurface_update(s, revision, &partial, sample, 7, sizeof(sample)) == UISURFACE_INVALID_ARGUMENT);
    CHECK(uisurface_update(s, revision, &partial, sample, 12, sizeof(sample) - 1) == UISURFACE_INVALID_ARGUMENT);
    CHECK(uisurface_update(s, revision, &partial, sample, SIZE_MAX, SIZE_MAX) == UISURFACE_OVERFLOW);
    CHECK(uisurface_update(s, revision, &(uisurface_rect){-10, 0, 1, 1}, NULL, 0, 0) == UISURFACE_OK);
    CHECK(uisurface_resize(s, 1e30, 4, 1) == UISURFACE_OVERFLOW);
    CHECK(memcmp(image.rgba, saved, sizeof(saved)) == 0 && !uisurface_take_damage(s, &damage));

    uisurface_repaint(s);
    CHECK(uisurface_take_damage(s, &damage) && damage.width == 4 && damage.height == 4);
    CHECK(uisurface_resize(s, 4, 4, 1) == UISURFACE_OK && uisurface_get_image(s, &image));
    CHECK(uisurface_resize(s, 4, 4, 1.25) == UISURFACE_OK && !uisurface_get_image(s, &image));
    CHECK(uisurface_update(s, revision, &partial, sample, 12, sizeof(sample)) == UISURFACE_STALE);
    CHECK(uisurface_resize(s, 0, 4, 1) == UISURFACE_OK && !uisurface_get_image(s, &image));
    uisurface_destroy(s);
}
