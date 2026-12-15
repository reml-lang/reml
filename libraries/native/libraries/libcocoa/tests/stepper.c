#include <libcocoa/libcocoa.h>
#include <libcocoa/stepper.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

static void count_action(void *context)
{
    ++*(unsigned *)context;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    CHECK(NSApplication_sharedApplication());
    CHECK(!libcocoa_stepper_create(0, 1, 0, 0));
    CHECK(!libcocoa_stepper_create(0, 1, NAN, 1));
    libcocoa_ref stepper = libcocoa_stepper_create(120, 130, 122, 0.5);
    CHECK(stepper && libcocoa_stepper_value(stepper) == 122);
    SEL wraps = sel_registerName("valueWraps");
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)stepper, wraps));
    CHECK(!libcocoa_stepper_set_wraps(NULL, true));
    CHECK(libcocoa_stepper_set_wraps(stepper, true));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)stepper, wraps));
    CHECK(!libcocoa_stepper_set_value(stepper, 131));
    CHECK(libcocoa_stepper_set_wraps(stepper, false));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)stepper, wraps));
    SEL autorepeat = sel_registerName("autorepeat");
    CHECK(!libcocoa_stepper_set_autorepeat(NULL, true));
    CHECK(libcocoa_stepper_set_autorepeat(stepper, false));
    CHECK(!((BOOL (*)(id, SEL))objc_msgSend)((id)stepper, autorepeat));
    CHECK(libcocoa_stepper_set_autorepeat(stepper, true));
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)stepper, autorepeat));
    unsigned calls = 0;
    CHECK(libcocoa_stepper_set_callback(stepper, count_action, &calls));
    CHECK(!libcocoa_stepper_set_value(stepper, 131));
    CHECK(libcocoa_stepper_set_value(stepper, 128.5));
    CHECK(libcocoa_stepper_value(stepper) == 128.5 && calls == 0);
    CHECK(!libcocoa_stepper_set_increment(NULL, 1.5));
    CHECK(!libcocoa_stepper_set_increment(stepper, 0));
    CHECK(!libcocoa_stepper_set_increment(stepper, INFINITY));
    CHECK(libcocoa_stepper_set_increment(stepper, 1.5));
    CHECK(((double (*)(id, SEL))objc_msgSend)((id)stepper, sel_registerName("increment")) == 1.5);
    CHECK(libcocoa_stepper_value(stepper) == 128.5 && calls == 0);

    CHECK(!libcocoa_stepper_set_range(NULL, 0, 4));
    CHECK(!libcocoa_stepper_set_range(stepper, 130, 120));
    CHECK(!libcocoa_stepper_set_range(stepper, -INFINITY, 130));
    CHECK(libcocoa_stepper_value(stepper) == 128.5);
    CHECK(libcocoa_stepper_set_range(stepper, 140, 150) && libcocoa_stepper_value(stepper) == 140);
    CHECK(libcocoa_stepper_set_range(stepper, 80, 90) && libcocoa_stepper_value(stepper) == 90);
    CHECK(libcocoa_stepper_set_range(stepper, 85, 95) && libcocoa_stepper_value(stepper) == 90);
    CHECK(((double (*)(id, SEL))objc_msgSend)((id)stepper, sel_registerName("increment")) == 1.5);
    CHECK(((BOOL (*)(id, SEL))objc_msgSend)((id)stepper, autorepeat) && calls == 0);

    id native = (id)stepper;
    id target = ((id (*)(id, SEL))objc_msgSend)(native, sel_registerName("target"));
    SEL action = ((SEL (*)(id, SEL))objc_msgSend)(native, sel_registerName("action"));
    CHECK(target && action);
    ((void (*)(id, SEL, id))objc_msgSend)(target, action, native);
    CHECK(calls == 1);
    CHECK(libcocoa_stepper_set_callback(stepper, NULL, NULL));
    CHECK(!((id (*)(id, SEL))objc_msgSend)(native, sel_registerName("target")));
    CHECK(!((SEL (*)(id, SEL))objc_msgSend)(native, sel_registerName("action")));
    libcocoa_release(stepper);
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
