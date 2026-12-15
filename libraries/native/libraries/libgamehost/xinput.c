/* 接続中のゲームパッドだけを高頻度で調べる。UI は入力変化があるときだけ起こす。 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <xinput.h>
#include <stdlib.h>
#include "gamehost.h"

typedef struct {
    uint32_t device;
    WORD buttons;
    ULONGLONG next;
} pad;

enum { CAPACITY = 256 };
struct gh_session {
    HANDLE worker, stop;
    SRWLOCK lock;
    gh_notify notify;
    void *data;
    uint32_t serial;
    pad pads[XUSER_MAX_COUNT];
    gh_event events[CAPACITY];
    unsigned head, count;
};

static void push(gh_session *s, gh_event event)
{
    AcquireSRWLockExclusive(&s->lock);
    bool wake = !s->count;
    if (s->count == CAPACITY) {
        s->events[0] = (gh_event){.kind = GH_LOST};
        s->head = 0;
        s->count = 1;
    }
    s->events[(s->head + s->count++) % CAPACITY] = event;
    ReleaseSRWLockExclusive(&s->lock);
    if (wake) s->notify(s->data);
}

bool gh_next(gh_session *s, gh_event *out)
{
    if (!s || !out) return false;
    AcquireSRWLockExclusive(&s->lock);
    bool ready = s->count > 0;
    if (ready) {
        *out = s->events[s->head];
        s->head = (s->head + 1) % CAPACITY;
        --s->count;
    }
    ReleaseSRWLockExclusive(&s->lock);
    return ready;
}

static void transition(gh_session *s, pad *p, bool connected, WORD buttons)
{
    static const WORD masks[] = {
        XINPUT_GAMEPAD_A, XINPUT_GAMEPAD_B, XINPUT_GAMEPAD_DPAD_LEFT,
        XINPUT_GAMEPAD_DPAD_RIGHT, XINPUT_GAMEPAD_DPAD_UP, XINPUT_GAMEPAD_DPAD_DOWN
    };
    if (!connected) {
        if (p->device) push(s, (gh_event){p->device, 0, GH_DISCONNECT, false});
        p->device = 0;
        return;
    }
    if (!p->device) {
        if (!++s->serial) ++s->serial;
        p->device = s->serial;
        p->buttons = buttons;
        return;
    }
    WORD changes = buttons ^ p->buttons;
    p->buttons = buttons;
    /* 反転時は前の方向を解除してから新しい方向を押す。 */
    for (unsigned down = 0; down < 2; ++down)
        for (unsigned i = 0; i < sizeof(masks) / sizeof(*masks); ++i)
            if ((changes & masks[i]) && !!(buttons & masks[i]) == down)
                push(s, (gh_event){p->device, (uint16_t)(i+1), GH_BUTTON, down != 0});
}

static DWORD WINAPI poll_pads(void *data)
{
    gh_session *s = data;
    DWORD delay = 0;
    while (WaitForSingleObject(s->stop, delay) == WAIT_TIMEOUT) {
        ULONGLONG now = GetTickCount64();
        delay = 1000;
        for (DWORD i = 0; i < XUSER_MAX_COUNT; ++i) {
            pad *p = &s->pads[i];
            if (now >= p->next) {
                XINPUT_STATE state = {0};
                bool connected = XInputGetState(i, &state) == ERROR_SUCCESS;
                transition(s, p, connected, state.Gamepad.wButtons);
                p->next = now + (connected ? 8 : 1000);
            }
            if (p->next - now < delay) delay = (DWORD)(p->next - now);
        }
    }
    return 0;
}

gh_session *gh_win32_pads(gh_notify notify, void *data)
{
    if (!notify) return NULL;
    gh_session *s = calloc(1, sizeof(*s));
    if (!s) return NULL;
    InitializeSRWLock(&s->lock);
    s->notify = notify;
    s->data = data;
    s->stop = CreateEventW(NULL, TRUE, FALSE, NULL);
    if (s->stop) s->worker = CreateThread(NULL, 0, poll_pads, s, 0, NULL);
    if (!s->worker) {
        if (s->stop) CloseHandle(s->stop);
        free(s);
        return NULL;
    }
    return s;
}

void gh_release(gh_session *s)
{
    if (!s) return;
    SetEvent(s->stop);
    WaitForSingleObject(s->worker, INFINITE);
    CloseHandle(s->worker);
    CloseHandle(s->stop);
    free(s);
}
