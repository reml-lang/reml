/* 実機器を必要としない XInput の状態遷移試験。 */
#include "../libraries/libgamehost/xinput.c"
#include <stdio.h>
#define CHECK(c) do { if (!(c)) { fprintf(stderr, "%d %s\n", __LINE__, #c); exit(1); } } while (0)
static void wake(void *context) { ++*(unsigned *)context; }

int main(void)
{
    unsigned wakes = 0;
    gh_session s = {.notify = wake, .data = &wakes};
    InitializeSRWLock(&s.lock);
    pad *p = &s.pads[0];
    gh_event e;
    transition(&s, p, true, 0);
    transition(&s, p, true, XINPUT_GAMEPAD_DPAD_RIGHT);
    transition(&s, p, true, XINPUT_GAMEPAD_DPAD_RIGHT);
    transition(&s, p, true, XINPUT_GAMEPAD_DPAD_LEFT);
    transition(&s, p, false, 0);
    CHECK(wakes == 1 && gh_next(&s, &e) && e.down && e.button == GH_RIGHT);
    uint32_t id = e.device;
    CHECK(gh_next(&s, &e) && !e.down && e.button == GH_RIGHT);
    CHECK(gh_next(&s, &e) && e.down && e.button == GH_LEFT);
    CHECK(gh_next(&s, &e) && e.kind == GH_DISCONNECT && e.device == id);
    CHECK(!gh_next(&s, &e));
    transition(&s, p, true, XINPUT_GAMEPAD_A);
    CHECK(p->device != id && !gh_next(&s, &e));
    for (unsigned i = 0; i <= CAPACITY; ++i)
        transition(&s, p, true, (i & 1) ? XINPUT_GAMEPAD_A : 0);
    CHECK(wakes == 2 && gh_next(&s, &e) && e.kind == GH_LOST);
    CHECK(gh_next(&s, &e) && e.button == GH_CONFIRM && !e.down && !gh_next(&s, &e));
    CHECK(!gh_win32_pads(NULL, NULL));
    gh_session *session = gh_win32_pads(wake, &wakes);
    CHECK(session);
    gh_release(session);
    return 0;
}
