/* Linux のジョイスティックだけを監視する。キーボードやマウスには接続しない。 */
#define _GNU_SOURCE
#include "gamehost.h"
#ifdef GH_JOYSTICK
#include <errno.h>
#include <fcntl.h>
#include <linux/joystick.h>
#include <poll.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/eventfd.h>
#include <sys/inotify.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <unistd.h>

enum { PAD_COUNT = 16, CAPACITY = 256, WATCH = PAD_COUNT, STOP = PAD_COUNT + 1 };
typedef struct {
    uint32_t id;
    uint16_t keys[KEY_MAX - BTN_MISC + 1];
    uint8_t axes[ABS_CNT];
    uint8_t buttons;
    uint8_t hat;
    bool active;
} pad;

struct gh_session {
    struct pollfd fds[PAD_COUNT + 2];
    pad pads[PAD_COUNT];
    uint32_t serial;
    pthread_t worker;
    pthread_mutex_t mutex;
    gh_notify notify;
    void *data;
    gh_event queue[CAPACITY];
    size_t head, count;
};

static void push(gh_session *s, gh_event e)
{
    pthread_mutex_lock(&s->mutex);
    bool wake = !s->count;
    if (s->count == CAPACITY || e.kind == GH_LOST) {
        s->head = 0;
        s->count = 0;
        s->queue[s->count++] = (gh_event){.kind = GH_LOST};
    }
    if (e.kind != GH_LOST) s->queue[(s->head + s->count++) % CAPACITY] = e;
    pthread_mutex_unlock(&s->mutex);
    if (wake) s->notify(s->data);
}

bool gh_next(gh_session *s, gh_event *out)
{
    if (!s || !out) return false;
    pthread_mutex_lock(&s->mutex);
    bool ready = s->count != 0;
    if (ready) {
        *out = s->queue[s->head];
        --s->count;
        s->head = (s->head + 1) % CAPACITY;
    }
    pthread_mutex_unlock(&s->mutex);
    return ready;
}

static unsigned key(uint16_t code)
{
    switch (code) {
    case BTN_SOUTH: return GH_CONFIRM;
    case BTN_EAST: return GH_BACK;
    case BTN_DPAD_LEFT: return GH_LEFT;
    case BTN_DPAD_RIGHT: return GH_RIGHT;
    case BTN_DPAD_UP: return GH_UP;
    case BTN_DPAD_DOWN: return GH_DOWN;
    default: return 0;
    }
}

static uint8_t bit(unsigned button)
{
    return (uint8_t)(1u << (button-1));
}

static void apply(gh_session *s, pad *p, struct js_event e)
{
    /* 初期状態は押下扱いしない。通常の入力後に初期状態が再送されたら
       カーネル側で欠落した可能性があるため、保持を解除する。 */
    bool initial = (e.type & JS_EVENT_INIT) != 0;
    if (initial && p->active) {
        push(s, (gh_event){.kind = GH_LOST});
        p->buttons = p->hat = 0;
    }
    p->active = !initial;
    uint8_t before = p->buttons | p->hat;
    switch (e.type & ~JS_EVENT_INIT) {
    case JS_EVENT_BUTTON: {
        unsigned button = key(p->keys[e.number]);
        if (!button) return;
        if (e.value) p->buttons |= bit(button);
        else p->buttons &= (uint8_t)~bit(button);
        break;
    }
    case JS_EVENT_AXIS: {
        if (e.number >= ABS_CNT) return;
        unsigned a = p->axes[e.number];
        if (a != ABS_HAT0X && a != ABS_HAT0Y) return;
        unsigned negative = a == ABS_HAT0X ? GH_LEFT : GH_UP;
        unsigned positive = negative + 1;
        p->hat &= (uint8_t)~(bit(negative) | bit(positive));
        if (e.value) p->hat |= bit(e.value < 0 ? negative : positive);
        break;
    }
    default: return;
    }
    if (initial) return;
    uint8_t after = p->buttons | p->hat;
    /* 軸の反転では、前の方向を離してから次の方向を押す。 */
    for (unsigned down = 0; down <= 1; ++down) {
        for (unsigned i = GH_CONFIRM; i <= GH_DOWN; ++i) {
            if (((before ^ after) & bit(i)) && !!(after & bit(i)) == down)
                push(s, (gh_event){p->id, (uint16_t)i, GH_BUTTON, down != 0});
        }
    }
}

static void connect_pad(gh_session *s, int index, int fd, pad next)
{
    next.id = ++s->serial;
    s->pads[index] = next;
    s->fds[index] = (struct pollfd){fd, POLLIN, 0};
}

static void discover(gh_session *s)
{
    for (int i = 0; i < PAD_COUNT && s->serial < UINT32_MAX; ++i) {
        if (s->fds[i].fd != -1) continue;
        char name[40];
        snprintf(name, sizeof name, "/dev/input/js%d", i);
        int fd = open(name, O_RDONLY | O_NONBLOCK | O_CLOEXEC | O_NOFOLLOW);
        if (fd < 0) continue;
        struct stat st;
        pad next = {0};
        if (fstat(fd, &st) || !S_ISCHR(st.st_mode) ||
            ioctl(fd, JSIOCGBTNMAP, next.keys) < 0 || ioctl(fd, JSIOCGAXMAP, next.axes) < 0) {
            close(fd);
            continue;
        }
        connect_pad(s, i, fd, next);
    }
}

static void *listen_pads(void *data)
{
    gh_session *s = data;
    for (;;) {
        int n = poll(s->fds, PAD_COUNT + 2, -1);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 || s->fds[STOP].revents) break;
        bool reconnect = false;
        for (int i = 0; i < PAD_COUNT; ++i) {
            struct pollfd *p = &s->fds[i];
            if (!p->revents) continue;
            struct js_event batch[32];
            ssize_t used = read(p->fd, batch, sizeof batch);
            if (used < 0 && (errno == EINTR || errno == EAGAIN)) continue;
            if (used <= 0 || (size_t)used % sizeof(batch[0])) {
                close(p->fd);
                p->fd = -1;
                reconnect = true;
                push(s, (gh_event){.device = s->pads[i].id, .kind = GH_DISCONNECT});
                continue;
            }
            for (size_t j = 0; j < (size_t)used / sizeof(batch[0]); ++j)
                apply(s, &s->pads[i], batch[j]);
        }
        if (reconnect && s->fds[WATCH].fd != -1) discover(s);
        if (s->fds[WATCH].revents) {
            char changes[4096];
            if (read(s->fds[WATCH].fd, changes, sizeof changes) > 0) discover(s);
        }
    }
    return NULL;
}

static gh_session *new_session(gh_notify notify, void *data)
{
    if (!notify) return NULL;
    gh_session *s = calloc(1, sizeof(*s));
    if (!s) return NULL;
    for (size_t i = 0; i < PAD_COUNT + 2; ++i) s->fds[i].fd = -1;
    if (pthread_mutex_init(&s->mutex, NULL)) {
        free(s);
        return NULL;
    }
    s->notify = notify;
    s->data = data;
    return s;
}

static void dispose_session(gh_session *s)
{
    for (size_t i = 0; i < PAD_COUNT + 2; ++i)
        if (s->fds[i].fd != -1) close(s->fds[i].fd);
    pthread_mutex_destroy(&s->mutex);
    free(s);
}

static gh_session *start(gh_session *s)
{
    s->fds[STOP] = (struct pollfd){eventfd(0, EFD_CLOEXEC), POLLIN, 0};
    if (s->fds[STOP].fd == -1 || pthread_create(&s->worker, NULL, listen_pads, s)) {
        dispose_session(s);
        return NULL;
    }
    return s;
}

gh_session *gh_linux_pads(gh_notify notify, void *data)
{
    gh_session *s = new_session(notify, data);
    if (!s) return NULL;
    int watcher = inotify_init1(IN_NONBLOCK | IN_CLOEXEC);
    if (watcher >= 0) {
        if (inotify_add_watch(watcher, "/dev/input", IN_CREATE | IN_MOVED_TO | IN_ATTRIB) >= 0)
            s->fds[WATCH] = (struct pollfd){watcher, POLLIN, 0};
        else close(watcher);
    }
    discover(s);
    if (s->fds[WATCH].fd == -1 && !s->serial) {
        dispose_session(s);
        return NULL;
    }
    return start(s);
}

void gh_release(gh_session *s)
{
    if (!s) return;
    uint64_t value = 1;
    while (write(s->fds[STOP].fd, &value, sizeof value) < 0 && errno == EINTR) {}
    pthread_join(s->worker, NULL);
    dispose_session(s);
}
#else
gh_session *gh_linux_pads(gh_notify notify, void *data)
{
    (void)notify;
    (void)data;
    return NULL;
}
void gh_release(gh_session *s) { (void)s; }
bool gh_next(gh_session *s, gh_event *out) { (void)s; (void)out; return false; }
#endif
