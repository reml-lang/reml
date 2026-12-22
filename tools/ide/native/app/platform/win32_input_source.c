#include "input_source.h"

#include <stdbool.h>
#include <windows.h>
#include <imm.h>

/* Vim's Normal mode needs keys that do not compose. Closing the input method of
 * the focused window does that, and opening it again restores Japanese. */

static bool remembered, was_open;

void input_source_use_ascii(void)
{
    if (remembered) return;
    const HWND window = GetFocus();
    const HIMC context = window ? ImmGetContext(window) : NULL;
    if (!context) return;
    was_open = ImmGetOpenStatus(context) != 0;
    if (was_open && ImmSetOpenStatus(context, FALSE)) remembered = true;
    ImmReleaseContext(window, context);
}

void input_source_restore(void)
{
    if (!remembered) return;
    remembered = false;
    const HWND window = GetFocus();
    const HIMC context = window ? ImmGetContext(window) : NULL;
    if (!context) return;
    ImmSetOpenStatus(context, was_open);
    ImmReleaseContext(window, context);
}
