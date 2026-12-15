/* 待機と窓の所有者は IDE のまま。Rust には入力と単調時刻だけを渡す。 */
#include "app_services.h"

typedef struct {
    const uint8_t *rgba;
    size_t stride, length;
    uint64_t tick;
    int32_t position;
} preview_output;

extern void *reml_preview_create(void);
extern void reml_preview_destroy(void *);
extern bool reml_preview_event(void *, uint64_t ns, uint16_t code, bool down);
extern bool reml_preview_step(void *, uint64_t ns, uint32_t width, uint32_t height, double scale,
                              preview_output *out);

static void require_preview(bool ok, const char *step)
{
    if (ok) return;
    fprintf(stderr, "ゲームペインの処理に失敗しました（%s）\n", step);
    exit(EXIT_FAILURE);
}

static uint64_t elapsed(app_state *app)
{
    return (uint64_t)((now_ms() - app->preview_start) * 1000000.);
}

static void release_key(void *context, const wh_key *key)
{
    app_state *app = context;
    if (app->preview_focus && (key->native_code == 123 || key->native_code == 124))
        reml_preview_event(app->preview, elapsed(app), key->native_code, false);
}

void preview_open(app_state *app)
{
    app->preview = reml_preview_create();
    require_preview(app->preview && wh_input_set_key_release(app->input, release_key) == WH_OK, "初期化");
    app->preview_start = now_ms();
    app->panel_shown = true;
}

void preview_paint(app_state *app, uisurface_rect area)
{
    uisurface_pixels pixels;
    uisurface_metrics metrics = uisurface_get_metrics(app->surface);
    if (uisurface_project(app->surface, area, &pixels) != UISURFACE_OK || !pixels.width || !pixels.height)
        return;
    preview_output out;
    if (!reml_preview_step(app->preview, elapsed(app), pixels.width, pixels.height, metrics.scale, &out)) {
        if (app->preview_test) require_preview(false, "固定更新");
        return;
    }
    if (uisurface_update(app->surface, metrics.generation, &area, out.rgba, out.stride, out.length) == UISURFACE_OK) {
        app->preview_tick = out.tick;
        app->preview_position = out.position;
    }
}

static void tick(void *context)
{
    app_state *app = context;
    if (!app->preview_focus) return;
    if (!app->panel_shown) { preview_focus(app, false); return; }
    preview_paint(app, arrange(app).panel);
}

void preview_focus(app_state *app, bool active)
{
    if (!app->preview || active == app->preview_focus) return;
    if (active) {
        if (editor_document(app->tab->ed)->composing || !app->focused) return;
        tree_focus_set(app, false);
        dismiss(app);
        app->panel_active = false;
        ime_context_blur(app->ime);
        wh_macos_input_set_text_client(app->input, NULL);
        app->preview_timer = libcocoa_timer_start(1. / 60., tick, app);
    } else {
        if (app->preview_timer) libcocoa_timer_stop(app->preview_timer);
        app->preview_timer = NULL;
        wh_macos_input_set_text_client(app->input, app->text_client);
        if (app->focused) ime_context_focus(app->ime);
    }
    app->preview_focus = active;
    reml_preview_event(app->preview, elapsed(app), 0, active);
    editor_set_focused(app->tab->ed, app->focused && !active);
    hold_caret(app, true);
    frame(app);
}

bool preview_key(app_state *app, const wh_key *key)
{
    if (key->modifiers & (WH_MOD_SUPER | WH_MOD_CONTROL | WH_MOD_ALT)) {
        preview_focus(app, false);
        return false;
    }
    if (key->native_code == 53) preview_focus(app, false);
    if (!key->repeat && (key->native_code == 123 || key->native_code == 124))
        reml_preview_event(app->preview, elapsed(app), key->native_code, true);
    return true;
}

void preview_close(app_state *app)
{
    if (!app->preview) return;
    if (app->preview_timer) libcocoa_timer_stop(app->preview_timer);
    app->preview_timer = NULL;
    libcocoa_watch_cancel(app->preview_watch);
    app->preview_watch = NULL;
    wh_input_set_key_release(app->input, NULL);
    reml_preview_destroy(app->preview);
    app->preview = NULL;
    app->preview_focus = false;
}

/* 実窓の試験。経過時間を進める間も IDE の実行ループを止めない。 */
static void verify_move(void *context)
{
    app_state *app = context;
    require_preview(app->preview_tick && app->preview_position > 0, "移動");
    const wh_key right = {.native_code = 124};
    release_key(app, &right);
    const wh_key shortcut = {.native_code = 1, .modifiers = WH_MOD_SUPER};
    require_preview(!preview_key(app, &shortcut) && !app->preview_focus && !app->preview_timer, "ショートカット");
    layout at = arrange(app);
    wh_pointer click = {.kind = WH_POINTER_DOWN, .x = at.editor.x + 20, .y = at.panel.y + 20};
    on_pointer(app, &click);
    require_preview(app->preview_focus, "再開");
    click.y = at.editor.y + 20;
    on_pointer(app, &click);
    require_preview(!app->preview_focus && !app->preview_timer, "編集へ復帰");
    printf("ゲームペイン 更新=%llu 移動=%d IME・ショートカット・編集へ復帰・閉鎖要求\n",
           (unsigned long long)app->preview_tick, app->preview_position);
    fflush(stdout);
    uint64_t serial = 0;
    require_preview(wh_window_request_close(app->window, &serial) == WH_OK && serial, "閉鎖");
}

void preview_check(void *context)
{
    app_state *app = context;
    /* 初回描画の完了より後に、窓のフォーカス通知が届くこともある。 */
    const bool first_check = !app->preview_watch;
    libcocoa_watch_cancel(app->preview_watch);
    app->preview_watch = NULL;
    if (!app->focused) {
        require_preview(now_ms() - app->preview_start < 5000., "窓のフォーカス待ち");
        /* 起動時にまだアプリが非アクティブなら、試験窓とその入力欄を改めて選ぶ。 */
        if (first_check) {
            libcocoa_application_activate();
            wh_window_request_focus(app->window);
            wh_input_take_focus(app->input);
        }
        app->preview_watch = libcocoa_watch_after(0.05, preview_check, app);
        require_preview(app->preview_watch != NULL, "フォーカス待ちの予約");
        return;
    }
    const document *doc = editor_document(app->tab->ed);
    const ime_client client = editor_ime_client(app->tab->ed);
    const ime_edit edit = {.type = IME_EDIT_SET_PREEDIT, .data.preedit = {
        .text = {"に", 3}, .replacement = {0, 0}, .selection = {3, 3}, .selection_visible = 1}};
    const ime_transaction transaction = {doc->revision, &edit, 1};
    uint64_t revision;
    require_preview(client.apply_transaction(client.userdata, &transaction, &revision) == IME_OK, "未確定文字");
    preview_focus(app, true);
    require_preview(!app->preview_focus && doc->composing, "変換中の移動を保留");
    const ime_edit clear = {.type = IME_EDIT_CLEAR_PREEDIT};
    const ime_transaction cancel = {revision, &clear, 1};
    require_preview(client.apply_transaction(client.userdata, &cancel, &revision) == IME_OK, "変換取消");
    require_preview(!doc->composing, "変換取消後の未確定文字");
    preview_focus(app, true);
    const wh_key right = {.native_code = 124};
    require_preview(app->preview_focus && on_key(app, &right), "右キー");
    app->preview_watch = libcocoa_watch_after(0.2, verify_move, app);
}
