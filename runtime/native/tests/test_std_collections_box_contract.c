#include "../include/reml_runtime.h"

#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#ifndef REML_PLATFORM_WINDOWS
#include <sys/wait.h>
#include <unistd.h>
#endif

static int released_payloads = 0;

static void record_release(void* payload) {
    assert(payload == (void*)(uintptr_t)0x1234);
    released_payloads += 1;
}

static void scalar_compatibility_path_is_tagged_and_single_use(void) {
    void* box = Box_u002Eof(42);
    assert(reml_get_type_tag(box) == REML_TAG_BOX);
    assert(Box_u002Eunbox(box) == 42);
    dec_ref(box);
}

static void last_drop_releases_unmoved_payload_once(void) {
    released_payloads = 0;
    void* payload = reml_foreign_owner_new((void*)(uintptr_t)0x1234, (void*)record_release);
    void* box = reml_box_from_owned(payload);
    assert(reml_get_type_tag(box) == REML_TAG_BOX);
    dec_ref(box);
    assert(released_payloads == 1);
}

static void take_moves_payload_out_of_box(void) {
    released_payloads = 0;
    void* payload = reml_foreign_owner_new((void*)(uintptr_t)0x1234, (void*)record_release);
    void* box = reml_box_from_owned(payload);
    void* moved = reml_box_take_owned(box);
    assert(moved == payload);
    dec_ref(box);
    assert(released_payloads == 0);
    dec_ref(moved);
    assert(released_payloads == 1);
}

static void take_string_moves_buffer_owner_out_of_wrapper(void) {
    char* data = (char*)mem_alloc(6);
    memcpy(data, "owned", 6);
    reml_string_register_owned_data(data);
    void* payload = reml_box_string((reml_string_t){data, 5});
    void* box = reml_box_from_owned(payload);

    void* moved = reml_box_take_owned(box);
    dec_ref(box);
    reml_string_t text = reml_take_unbox_string(moved);
    assert(text.length == 5);
    assert(memcmp(text.data, "owned", 5) == 0);

    // Re-boxing the moved value installs a normal owner again; its last drop
    // reclaims the registered buffer exactly once.
    dec_ref(reml_box_string(text));
}

#ifndef REML_PLATFORM_WINDOWS
static void assert_child_fails(void (*operation)(void)) {
    pid_t child = fork();
    assert(child >= 0);
    if (child == 0) {
        operation();
        _exit(0);
    }
    int status = 0;
    assert(waitpid(child, &status, 0) == child);
    assert(WIFEXITED(status));
    assert(WEXITSTATUS(status) == 1);
}

static void take_null_box(void) {
    (void)reml_box_take_owned(NULL);
}

static void take_wrong_tag(void) {
    (void)reml_box_take_owned(reml_box_i64(1));
}

static void take_box_twice(void) {
    void* box = reml_box_from_owned(reml_box_i64(1));
    void* payload = reml_box_take_owned(box);
    dec_ref(payload);
    (void)reml_box_take_owned(box);
}

static void invalid_box_inputs_fail_closed(void) {
    assert_child_fails(take_null_box);
    assert_child_fails(take_wrong_tag);
    assert_child_fails(take_box_twice);
}
#endif

int main(void) {
    scalar_compatibility_path_is_tagged_and_single_use();
    last_drop_releases_unmoved_payload_once();
    take_moves_payload_out_of_box();
    take_string_moves_buffer_owner_out_of_wrapper();
#ifndef REML_PLATFORM_WINDOWS
    invalid_box_inputs_fail_closed();
#endif
    puts("std.collections Box contract tests passed");
    return 0;
}
