#include "libcocoa/input_view.h"
#include "libcocoa/interface.h"
#include "libcocoa/native.h"
#include "libcocoa/windows.h"

#include <objc/message.h>
#include <objc/runtime.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static int presses, repeats;

static bool key(void *context, const libcocoa_input_key *pressed)
{
    (void)context;
    if (pressed->repeat) ++repeats;
    else ++presses;
    return true;
}

/* A stand-in for the text input client, which takes every event it is given.
 * Anything but a press would be typed again by an input method. */
static int offered_presses, offered_other;

static BOOL handle_event(id self, SEL selector, id event)
{
    (void)self;
    (void)selector;
    const unsigned long type = ((unsigned long (*)(id, SEL))objc_msgSend)(event, sel_registerName("type"));
    if (type == 10) ++offered_presses; /* NSEventTypeKeyDown */
    else ++offered_other;
    return YES;
}

static id no_context(id self, SEL selector)
{
    (void)self;
    (void)selector;
    return nil;
}

static id stand_in(void)
{
    Class type = objc_allocateClassPair(objc_getClass("NSObject"), "LibcocoaTestClient", 0);
    CHECK(type);
    CHECK(class_addMethod(type, sel_registerName("handleEvent:"), (IMP)handle_event, "c@:@"));
    CHECK(class_addMethod(type, sel_registerName("textInputContext"), (IMP)no_context, "@@:"));
    objc_registerClassPair(type);
    return ((id (*)(Class, SEL))objc_msgSend)(type, sel_registerName("new"));
}

static void send(libcocoa_ref window, uint16_t code, bool down, bool repeat)
{
    libcocoa_ref event = libcocoa_key_event(window, code ? "b" : "a", code, down, repeat);
    CHECK(event && libcocoa_window_send_event(window, event));
    libcocoa_release(event);
}

static double now(void)
{
    struct timespec time;
    clock_gettime(CLOCK_MONOTONIC, &time);
    return (double)time.tv_sec + (double)time.tv_nsec / 1e9;
}

static void run_for(double seconds)
{
    const double end = now() + seconds;
    while (now() < end) libcocoa_run_loop_step(0.005);
}

int main(void)
{
    CHECK(libcocoa_application_initialize());
    libcocoa_ref window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 200, 100, "repeat");
    static const libcocoa_input_view_callbacks callbacks = {.key = key};
    static int context;
    libcocoa_ref view = libcocoa_input_view_create(&callbacks, &context);
    CHECK(window && view && libcocoa_input_view_attach(view, libcocoa_window_content(window)));
    CHECK(libcocoa_input_view_take_focus(view));

    CHECK(!libcocoa_input_view_set_key_repeat(view, 0.1, 0));
    CHECK(!libcocoa_input_view_set_key_repeat(view, -1, -1));

    /* The system's repeats pass through at first, and nothing is added. */
    send(window, 0, true, false);
    send(window, 0, true, true);
    run_for(0.1);
    send(window, 0, false, false);
    CHECK(presses == 1 && repeats == 1);

    /* Own repetition drops the system's and waits for the delay. */
    CHECK(libcocoa_input_view_set_key_repeat(view, 0.15, 0.02));
    presses = repeats = 0;
    send(window, 0, true, false);
    send(window, 0, true, true);
    run_for(0.05);
    CHECK(presses == 1 && repeats == 0);
    run_for(0.3);
    CHECK(repeats >= 3);
    send(window, 0, false, false);
    int stopped = repeats;
    run_for(0.1);
    CHECK(repeats == stopped && presses == 1);

    /* Releasing another key does not end it; pressing another one replaces it. */
    presses = repeats = 0;
    send(window, 0, true, false);
    send(window, 1, false, false);
    run_for(0.3);
    CHECK(repeats >= 3);
    send(window, 1, true, false);
    stopped = repeats;
    run_for(0.05);
    CHECK(presses == 2 && repeats == stopped);

    /* Changing the times or losing focus ends it. */
    CHECK(libcocoa_input_view_set_key_repeat(view, 0, 0));
    run_for(0.25);
    CHECK(repeats == stopped);
    /* With a text input client, a press and release are one input. */
    const id client = stand_in();
    libcocoa_input_view_set_text_input(view, (libcocoa_ref)client);
    send(window, 0, true, false);
    send(window, 0, false, false);
    CHECK(offered_presses == 1 && offered_other == 0);
    CHECK(libcocoa_input_view_set_key_repeat(view, 0.1, 0.02));
    send(window, 0, true, false);
    run_for(0.25);
    send(window, 0, false, false);
    CHECK(offered_presses >= 4 && offered_other == 0);
    libcocoa_input_view_set_text_input(view, NULL);

    CHECK(libcocoa_input_view_set_key_repeat(view, 0.02, 0.02));
    send(window, 0, true, false);
    libcocoa_input_view_invalidate(view);
    stopped = repeats;
    run_for(0.1);
    CHECK(repeats == stopped);

    libcocoa_release(view);
    libcocoa_release(window);
    return EXIT_SUCCESS;
}
