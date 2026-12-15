/* 実機器に触れず、Linux の js_event 列をパイプから同じ監視処理に渡す。 */
#include "../libraries/libgamehost/joystick.c"

#define CHECK(x) do { if (!(x)) { fprintf(stderr, "パッド %d: %s\n", __LINE__, #x); exit(1); } } while (0)
static void notify(void *data)
{
    uint64_t one = 1;
    CHECK(write(*(int *)data, &one, sizeof one) == sizeof one);
}

static gh_event take(gh_session *s)
{
    gh_event e;
    if (gh_next(s, &e)) return e;
    struct pollfd p = {*(int *)s->data, POLLIN, 0};
    for (;;) {
        uint64_t signals;
        CHECK(poll(&p, 1, 2000) > 0);
        CHECK(read(p.fd, &signals, sizeof signals) == sizeof signals);
        if (gh_next(s, &e)) return e;
    }
}

static void check(gh_session *s, unsigned button, bool down)
{
    gh_event e = take(s);
    CHECK(e.device == 1 && e.kind == GH_BUTTON && e.button == button && e.down == down);
}

int main(void)
{
    int signal = eventfd(0, EFD_CLOEXEC);
    CHECK(signal >= 0);
    gh_session *s = new_session(notify, &signal);
    CHECK(s);
    int ends[2];
    CHECK(!pipe2(ends, O_NONBLOCK | O_CLOEXEC));
    pad mapping = {.keys = {BTN_SOUTH, BTN_EAST, BTN_DPAD_LEFT}, .axes = {ABS_HAT0X, ABS_HAT0Y}};
    connect_pad(s, 0, ends[0], mapping);
    CHECK(start(s));
    const struct js_event values[] = {
        {0,0,JS_EVENT_INIT | JS_EVENT_BUTTON,0},
        {0,1,JS_EVENT_BUTTON,0}, {0,1,JS_EVENT_BUTTON,0}, {0,0,JS_EVENT_BUTTON,0},
        {0,32767,JS_EVENT_AXIS,0}, {0,-32767,JS_EVENT_AXIS,0},
        {0,1,JS_EVENT_BUTTON,2}, {0,0,JS_EVENT_AXIS,0}, {0,0,JS_EVENT_BUTTON,2},
        {0,-1,JS_EVENT_AXIS,1}, {0,0,JS_EVENT_AXIS,1},
        {0,1,JS_EVENT_BUTTON,1}, {0,0,JS_EVENT_INIT | JS_EVENT_BUTTON,1}
    };
    /* 途中の初期化より前の押下、解放、軸の反転を先に確認する。 */
    size_t first = sizeof(values) - sizeof(values[0]);
    CHECK(write(ends[1], values, first) == (ssize_t)first);
    check(s, GH_CONFIRM, true);
    check(s, GH_CONFIRM, false);
    check(s, GH_RIGHT, true);
    check(s, GH_RIGHT, false);
    check(s, GH_LEFT, true);
    check(s, GH_LEFT, false);
    check(s, GH_UP, true);
    check(s, GH_UP, false);
    check(s, GH_BACK, true);
    CHECK(write(ends[1], (const char *)values + first, sizeof(values[0])) == sizeof(values[0]));
    CHECK(take(s).kind == GH_LOST);
    close(ends[1]);
    gh_event lost = take(s);
    CHECK(lost.kind == GH_DISCONNECT && lost.device == 1);
    gh_release(s);

    s = new_session(notify, &signal);
    CHECK(s);
    connect_pad(s, 0, -1, mapping);
    connect_pad(s, 0, -1, mapping);
    CHECK(s->pads[0].id == 2);
    for (int i = 0; i <= CAPACITY; ++i)
        push(s, (gh_event){2,GH_CONFIRM,GH_BUTTON,i % 2 == 0});
    CHECK(take(s).kind == GH_LOST);
    CHECK(take(s).device == 2);
    CHECK(!gh_next(s, &lost));
    /* 入力のない監視を解放しても poll 待ちが残らない。 */
    CHECK(start(s));
    gh_release(s);
    close(signal);
    puts("押下、解放、軸反転、切断、再接続、欠落、過負荷、監視終了を確認");
    return 0;
}
