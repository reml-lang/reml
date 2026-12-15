#include "egl_test.h"
#include <gpusurface.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(expr) do { if (!(expr)) { \
    fprintf(stderr, "段階 %d 行 %d: %s\n", stage, __LINE__, #expr); exit(1); \
} } while (0)

static void exercise(const char *library, enum stage stage)
{
    gp_device *device = NULL;
    gp_surface *surface = NULL;
    fail_at(stage == RESIZE ? SUCCESS : stage);
    unsigned count = swaps();
    gp_result result = gp_open(library, &device);
    if (stage >= GET_PLATFORM && stage <= CONTEXT) {
        CHECK(result == GP_UNAVAILABLE && !device);
    } else {
        CHECK(result == GP_OK);
        result = gp_attach(device, &count, &surface);
        if (stage == SURFACE) {
            CHECK(result == GP_FAILED && !surface);
        } else {
            CHECK(result == GP_OK);
            CHECK(gp_begin(surface, 0, 64) == GP_SUSPENDED);
            result = gp_begin(surface, 64, 64);
            if (stage == CURRENT || stage == QUERY) {
                CHECK(result == GP_FAILED);
            } else {
                CHECK(result == GP_OK);
                CHECK(gp_close(device) == GP_BUSY);
                CHECK(gp_detach(surface) == GP_BUSY);
                CHECK(gp_finish(surface, false) == GP_OK && swaps() == count);
                CHECK(gp_begin(surface, 64, 64) == GP_OK);
                if (stage == RESIZE) fail_at(RESIZE);
                gp_result expected = stage == LOSS ? GP_LOST : stage == SWAP ? GP_FAILED :
                                     stage == RESIZE ? GP_RESIZED : GP_OK;
                CHECK(gp_finish(surface, true) == expected);
                CHECK(gp_finish(surface, true) == GP_INVALID);
                if (stage == LOSS) CHECK(gp_begin(surface, 64, 64) == GP_LOST);
            }
            CHECK(gp_detach(surface) == GP_OK);
        }
        CHECK(gp_close(device) == GP_OK);
    }
    CHECK(outstanding() == 0 && swaps() == count + (stage == SUCCESS));
}

int main(int argc, char **argv)
{
    if (argc != 2) return 1;
    for (enum stage stage = GET_PLATFORM; stage <= LOSS; ++stage) exercise(argv[1], stage);
    exercise(argv[1], SUCCESS);
    return 0;
}
