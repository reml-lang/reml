#include <stddef.h>
#include <stdlib.h>
#include <windowhost/windowhost.h>

int main(void)
{
    wh_context *context = NULL;
    /* This C executable has not initialized NSApplication. */
    return wh_context_create(&context) == WH_PLATFORM_ERROR && context == NULL
        ? EXIT_SUCCESS : EXIT_FAILURE;
}
