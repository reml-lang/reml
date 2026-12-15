#include "libcocoa/input_view.h"
#include "libcocoa/interface.h"
#include "libcocoa/native.h"
#include "libcocoa/windows.h"

#include <stdio.h>
#include <stdlib.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static libcocoa_input_pointer last;
static int count;

static void pointer(void *context, const libcocoa_input_pointer *received)
{
    (void)context;
    last = *received;
    ++count;
}

static void send(libcocoa_ref window, libcocoa_input_pointer_kind kind, libcocoa_input_button button,
                 unsigned modifiers)
{
    libcocoa_ref event = libcocoa_pointer_event(window, 40, 30, kind, button, modifiers);
    CHECK(event && libcocoa_window_send_event(window, event));
    libcocoa_release(event);
}

int main(void)
{
    CHECK(libcocoa_application_initialize());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 200, 100, "pointer");
    static const libcocoa_input_view_callbacks callbacks = {.pointer = pointer};
    static int context;
    libcocoa_ref view = libcocoa_input_view_create(&callbacks, &context);
    CHECK(window && view && libcocoa_input_view_attach(view, libcocoa_window_content(window)));

    /* Pointer events are routed by position, which needs a window on screen. */
    libcocoa_window_present(window, NULL, true);
    libcocoa_run_loop_step(0.05);

    static const libcocoa_input_pointer_kind kinds[] = {
        LIBCOCOA_INPUT_POINTER_DOWN, LIBCOCOA_INPUT_POINTER_DRAG, LIBCOCOA_INPUT_POINTER_UP};
    static const libcocoa_input_button buttons[] = {LIBCOCOA_INPUT_BUTTON_PRIMARY, LIBCOCOA_INPUT_BUTTON_MIDDLE,
                                                    LIBCOCOA_INPUT_BUTTON_SECONDARY};
    for (int b = 0; b < 3; ++b) {
        for (int k = 0; k < 3; ++k) {
            const int before = count;
            send(window, kinds[k], buttons[b], LIBCOCOA_MODIFIER_OPTION);
            CHECK(count == before + 1);
            CHECK(last.kind == kinds[k] && last.button == buttons[b]);
            CHECK(last.modifiers == LIBCOCOA_MODIFIER_OPTION && last.x == 40 && last.y == 30);
        }
    }

    libcocoa_input_view_invalidate(view);
    libcocoa_release(view);
    libcocoa_release(window);
    return EXIT_SUCCESS;
}
