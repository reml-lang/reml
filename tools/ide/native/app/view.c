#include "app_state.h"
#include "app_services.h"
#include <uicomponents/layout.h>

/* Where things go and how they are drawn: the layout, the file list, the tab bar, the status line and the frame that puts them together. */

/* The title bar shows the file and whether it has unsaved changes. */
static void update_title(app_state *app)
{
    if (!app->window) return;
    const char *name = file_name(&app->tab->file);
    char title[sizeof(app->title)];
    snprintf(title, sizeof(title), "%s — Reml IDE", name ? name : "無題");
    const bool edited = editor_modified(app->tab->ed);
    if (!strcmp(title, app->title) && edited == app->title_edited) return;
    memcpy(app->title, title, sizeof(title));
    app->title_edited = edited;
    libcocoa_ref window = wh_macos_window(app->window);
    libcocoa_window_set_title(window, title);
    libcocoa_window_set_document_edited(window, edited);
}

/* Whole units, and the limit wins in a window too small for the minimum. */
static double within(double value, double minimum, double maximum)
{
    if (value < minimum) value = minimum;
    if (value > maximum) value = maximum;
    return value > 0 ? (double)(long)value : 0;
}

double tree_width_for(const app_state *app, double wanted)
{
    return within(wanted, MIN_TREE, uisurface_get_metrics(app->surface).width - MIN_EDITOR_WIDTH);
}

double panel_height_for(const app_state *app, double wanted)
{
    return within(wanted, MIN_PANEL, uisurface_get_metrics(app->surface).height -
                  2 * rows_height(app->list_painter) - TAB_PADDING - MIN_EDITOR_HEIGHT);
}

/* The status line shows the problems of the analysis, so it has room only while
 * that is on. What has to be told whatever the setting keeps it: a file that
 * changed on the disk, an unsaved backup that failed, and the last request's
 * note. */
static bool status_shown(const app_state *app)
{
    if (app->settings.analysis || app->keep_failed || keys_enabled(app)) return true;
    const document *doc = editor_document(app->tab->ed);
    if (app->tab->notice == DISK_CONFLICT || app->tab->notice == DISK_REMOVED ||
        app->tab->notice == DISK_UNREADABLE) return true;
    if (app->tab->notice == DISK_RELOADED && app->tab->notice_version == doc->text_version) return true;
    return app->note[0] && app->note_revision == doc->revision;
}

layout arrange(const app_state *app)
{
    const uisurface_metrics metrics = uisurface_get_metrics(app->surface);
    layout at = {0};
    /* 左右と上下の分割を一度だけ決め、描画、入力、ドラッグで共有する。 */
    const bool tree = app->tree_shown && explorer_root(app->files);
    UicLayout rows[] = {
        {.grow = 1},
        {.preferred.height = app->panel_shown ? (float)panel_height_for(app, app->panel_height) : 0},
    };
    UicLayout columns[] = {
        {.preferred.width = tree ? (float)tree_width_for(app, app->tree_width) : 0},
        {.direction = UIC_COLUMN, .children = rows, .count = app->panel_shown ? 2 : 1,
         .gap = 1, .grow = 1},
    };
    UicLayout root = {.direction = UIC_ROW, .children = columns + (tree ? 0 : 1),
                      .count = tree ? 2 : 1, .gap = 1};
    if (!uic_layout(&root, (UicRect){0, 0, (float)metrics.width, (float)metrics.height})) return at;
    if (tree) at.tree = (uisurface_rect){0, 0, columns[0].bounds.width, columns[0].bounds.height};
    if (app->panel_shown) {
        const UicRect r = rows[1].bounds;
        at.panel = (uisurface_rect){r.x, r.y, r.width, r.height};
    }
    const double left = rows[0].bounds.x, bottom = rows[0].bounds.height;
    const double status = status_shown(app) ? rows_height(app->list_painter) : 0;
    at.status = (uisurface_rect){left, bottom - status, metrics.width - left, status};
    const double tabs = rows_height(app->list_painter) + TAB_PADDING;
    at.tabs = (uisurface_rect){left, 0, metrics.width - left, tabs};
    const double find = findbar_height(app->bar);
    if (find > 0) at.find = (uisurface_rect){left, tabs, metrics.width - left, find};
    at.editor = (uisurface_rect){left, tabs + find, metrics.width - left, bottom - status - tabs - find};
    return at;
}

bool inside(uisurface_rect area, double x, double y)
{
    return x >= area.x && y >= area.y && x < area.x + area.width && y < area.y + area.height;
}

/* The strip that drags the edge of the file list. It keeps off a scroll bar. */
uisurface_rect tree_grip(const app_state *app, layout at)
{
    if (at.tree.width <= 0) return (uisurface_rect){0};
    const double inside = app->tree_bars.vertical.track.width > 0 ? 0 : GRIP;
    return (uisurface_rect){at.tree.width - inside, 0, 2 * GRIP + 1, at.tree.height};
}

/* The status line and the top of the output drag the edge between them. */
uisurface_rect panel_grip(const app_state *app, layout at)
{
    if (!app->panel_shown) return (uisurface_rect){0};
    return (uisurface_rect){at.status.x, at.status.y, at.status.width, at.panel.y + GRIP - at.status.y};
}

/* Tells the system which pointer to show where. It arrows everywhere else. */
static void update_cursors(app_state *app, layout at)
{
    if (!app->input) return;
    uisurface_rect bars[4] = {{0}};
    editor_scrollbar_areas(app->tab->ed, &bars[0], &bars[1]);
    if (app->panel_shown) editor_scrollbar_areas(app->panel, &bars[2], &bars[3]);
    const struct { uisurface_rect area; wh_cursor cursor; } wanted[CURSOR_AREAS] = {
        {at.editor, WH_CURSOR_TEXT},
        {app->panel_shown ? at.panel : (uisurface_rect){0}, WH_CURSOR_TEXT},
        {bars[0], WH_CURSOR_ARROW},
        {bars[1], WH_CURSOR_ARROW},
        {bars[2], WH_CURSOR_ARROW},
        {bars[3], WH_CURSOR_ARROW},
        {{at.editor.x, at.editor.y, editor_gutter_width(app->tab->ed), at.editor.height}, WH_CURSOR_ARROW},
        {at.tabs, WH_CURSOR_ARROW},
        {at.find, WH_CURSOR_ARROW},
        {app->popup, WH_CURSOR_ARROW},
        {panel_grip(app, at), WH_CURSOR_RESIZE_UP_DOWN},
        {tree_grip(app, at), WH_CURSOR_RESIZE_LEFT_RIGHT}, /* Over the others. */
    };
    wh_cursor_area areas[CURSOR_AREAS];
    memset(areas, 0, sizeof(areas));
    size_t count = 0;
    for (size_t i = 0; i < CURSOR_AREAS; ++i) {
        const uisurface_rect area = wanted[i].area;
        if (area.width <= 0 || area.height <= 0) continue;
        areas[count].x = area.x;
        areas[count].y = area.y;
        areas[count].width = area.width;
        areas[count].height = area.height;
        areas[count].cursor = wanted[i].cursor;
        ++count;
    }
    if (count == app->cursor_count && !memcmp(areas, app->cursors, sizeof(areas))) return;
    memcpy(app->cursors, areas, sizeof(areas));
    app->cursor_count = count;
    wh_input_set_cursor_areas(app->input, areas, count);
}

/* Untitled and .reml documents are treated as Reml. */
bool is_reml(const app_state *app)
{
    const char *name = file_name(&app->tab->file);
    const size_t length = name ? strlen(name) : 0;
    return !name || (length > 5 && !strcmp(name + length - 5, ".reml"));
}

void choose_highlight(app_state *app) { highlight_set_enabled(app->tab->colors, is_reml(app)); }

/* The text of a row of the file list, which the caller frees, and how far it is
 * indented. */
static char *tree_row(uic_tree *tree, size_t row, uic_item *item, float *indent)
{
    unsigned depth;
    *item = uic_tree_row(tree, row, &depth);
    *indent = (float)depth * 14;
    const bool folder = uic_tree_is_container(tree, *item);
    const char *label = uic_tree_label(tree, *item);
    const size_t size = strlen(label) + 8;
    char *text = malloc(size);
    if (text) snprintf(text, size, "%s %s", folder ? (uic_tree_is_open(tree, *item) ? "▾" : "▸") : "  ", label);
    return text;
}

/* The widest row, including those out of view. */
static double measure_tree(app_state *app)
{
    uic_tree *tree = explorer_tree(app->files);
    double widest = 0;
    for (size_t i = 0, count = uic_tree_row_count(tree); i < count; ++i) {
        uic_item item;
        float indent;
        char *text = tree_row(tree, i, &item, &indent);
        const double width = text ? indent + rows_text_width(app->list_painter, text) + 16 : 0;
        if (width > widest) widest = width;
        free(text);
    }
    return widest;
}

static void paint_tree(app_state *app, uisurface_rect frame)
{
    uic_tree *tree = explorer_tree(app->files);
    const size_t count = uic_tree_row_count(tree);
    const double height = rows_height(app->list_painter);
    if (!app->tree_measured) {
        app->tree_widest = measure_tree(app);
        app->tree_measured = true;
    }
    /* The limits depend on the view, which depends on which bars there are. */
    for (int pass = 0; pass < 2; ++pass) {
        app->tree_bars = scrollbar_layout(frame, app->tree_widest, (double)count * height,
                                          app->tree_scroll_x, app->tree_scroll);
        const double down = (double)count * height - app->tree_bars.view.height + height;
        const double across = app->tree_widest - app->tree_bars.view.width;
        if (app->tree_scroll > down) app->tree_scroll = down;
        if (app->tree_scroll < 0) app->tree_scroll = 0;
        if (app->tree_scroll_x > across) app->tree_scroll_x = across;
        if (app->tree_scroll_x < 0) app->tree_scroll_x = 0;
    }
    scroll_area *bars = &app->tree_bars;
    bars->vertical.content = (double)count * height + height;
    const uisurface_rect area = bars->view;
    /* Only the rows on screen are prepared. */
    const size_t first = (size_t)(app->tree_scroll / height);
    const size_t shown = (size_t)(area.height / height) + 2;
    row_item *items = calloc(shown, sizeof(*items));
    char **texts = calloc(shown, sizeof(*texts));
    size_t used = 0;
    uic_item *chosen = app->tree_set.count ? malloc(app->tree_set.count * sizeof(*chosen)) : NULL;
    size_t chosen_count = 0;
    for (size_t i = 0; chosen && i < app->tree_set.count; ++i) {
        const uic_item found = explorer_find(app->files, app->tree_set.items[i]);
        if (found) chosen[chosen_count++] = found;
    }
    const uic_item focus = app->tree_sel ? explorer_find(app->files, app->tree_sel) : UIC_ITEM_NONE;
    const bool lifting = app->drag == ON_TREE_ITEM && app->reordering && app->drag_path;
    const uic_item lifted = lifting ? explorer_find(app->files, app->drag_path) : UIC_ITEM_NONE;
    const bool lifting_set = lifting && pathset_contains(&app->tree_set, app->drag_path);
    for (; items && texts && used < shown && first + used < count; ++used) {
        uic_item item;
        float indent;
        texts[used] = tree_row(tree, first + used, &item, &indent);
        if (!texts[used]) break;
        bool is_chosen = false;
        for (size_t i = 0; i < chosen_count && !is_chosen; ++i) is_chosen = chosen[i] == item;
        items[used] = (row_item){.text = texts[used], .indent = indent - (float)app->tree_scroll_x,
                                 .color = item == lifted || (lifting_set && is_chosen) ? app->theme->dim
                                                                                      : app->theme->foreground,
                                 .background = (lifting && app->drop_item != UIC_ITEM_NONE && app->drop_state == 1 &&
                                                item == app->drop_item) ? app->theme->popup_selected
                                             : is_chosen ? (app->tree_focus ? app->theme->popup_selected : app->theme->selection)
                                             : item == app->tree_current ? app->theme->current : 0};
    }
    rows_paint(app->list_painter, app->surface, area, app->tree_scroll - (double)first * height,
               items, used, app->theme->tree);
    for (size_t i = 0; texts && i < used; ++i) free(texts[i]);
    free(texts);
    free(items);
    free(chosen);
    if (app->tree_focus && focus != UIC_ITEM_NONE) {
        /* The row the keys act on. */
        const double top = area.y + (double)uic_tree_row_of(tree, focus) * height - app->tree_scroll;
        if (top >= area.y - 1 && top + height <= area.y + area.height + 1) {
            const uisurface_rect sides[4] = {{area.x, top, area.width, 1}, {area.x, top + height - 1, area.width, 1},
                                             {area.x, top, 1, height}, {area.x + area.width - 1, top, 1, height}};
            for (int i = 0; i < 4; ++i) rows_paint(app->list_painter, app->surface, sides[i], 0, NULL, 0, app->theme->caret);
        }
    }
    if (lifting && app->drop_state) {
        /* Where it would land, outlined: in the accent colour if it may, in the error colour if not. */
        const uint32_t outline = app->drop_state == 1 ? app->theme->caret : app->theme->error;
        uisurface_rect box = area;
        if (app->drop_item != UIC_ITEM_NONE) {
            box.y = area.y + (double)uic_tree_row_of(tree, app->drop_item) * height - app->tree_scroll;
            box.height = height;
        }
        const double top = box.y < area.y ? area.y : box.y;
        const double bottom = box.y + box.height > area.y + area.height ? area.y + area.height : box.y + box.height;
        if (bottom > top) {
            const uisurface_rect sides[4] = {{box.x, top, box.width, 1}, {box.x, bottom - 1, box.width, 1},
                                             {box.x, top, 1, bottom - top}, {box.x + box.width - 1, top, 1, bottom - top}};
            for (int i = 0; i < 4; ++i) rows_paint(app->list_painter, app->surface, sides[i], 0, NULL, 0, outline);
        }
    }
    if (lifting) {
        /* The dragged name, which follows the pointer inside the list. */
        char note[300] = "";
        if (app->drop_state == 1) snprintf(note, sizeof(note), "→ %s", app->drop_name);
        else if (app->drop_state == 2) snprintf(note, sizeof(note), "移せません");
        char label[64];
        snprintf(label, sizeof(label), "%zu 個の項目", app->tree_set.count);
        const row_item ghost = {.text = lifting_set && app->tree_set.count > 1 ? label : base_name(app->drag_path),
                                .note = note[0] ? note : NULL, .indent = 4,
                                .color = app->theme->foreground};
        double width = rows_text_width(app->list_painter, ghost.text) + 28 + (note[0] ?
                       rows_text_width(app->list_painter, note) + 24 : 0);
        if (width > frame.width - 8) width = frame.width - 8;
        uisurface_rect at = {app->drag_x + 14, app->drag_y + 8, width, height};
        if (at.x + at.width > frame.x + frame.width - 4) at.x = frame.x + frame.width - 4 - at.width;
        if (at.x < frame.x + 4) at.x = frame.x + 4;
        if (at.y + at.height > frame.y + frame.height - 2) at.y = frame.y + frame.height - 2 - at.height;
        if (at.y < frame.y + 2) at.y = frame.y + 2;
        rows_paint(app->list_painter, app->surface, at, 0, &ghost, 1, app->theme->popup);
        const uint32_t edge = app->drop_state == 2 ? app->theme->error : app->theme->caret;
        const uisurface_rect lines[4] = {{at.x, at.y, at.width, 1}, {at.x, at.y + at.height - 1, at.width, 1},
                                         {at.x, at.y, 1, at.height}, {at.x + at.width - 1, at.y, 1, at.height}};
        for (int i = 0; i < 4; ++i) rows_paint(app->list_painter, app->surface, lines[i], 0, NULL, 0, edge);
    }
    scrollbar_paint(app->surface, &bars->vertical, app->theme->tree, app->theme->foreground);
    scrollbar_paint(app->surface, &bars->horizontal, app->theme->tree, app->theme->foreground);
    scrollbar_fill(app->surface, bars->corner, app->theme->tree);
}

/* Problem counts, and the message for the line with the caret. */
static void paint_status(app_state *app, uisurface_rect area, uint64_t generation)
{
    if (area.height <= 0) return;
    const document *doc = editor_document(app->tab->ed);
    const size_t errors = problems_count(app->tab->found, true), warnings = problems_count(app->tab->found, false);
    const char *message = problems_on_line(app->tab->found, doc_line_of(doc, (size_t)doc->selection.cursor));
    const char *notice =
        app->tab->notice == DISK_RELOADED && app->tab->notice_version == doc->text_version
            ? "外部の変更を読み込みました（⌘Z で戻せます）"
        : app->tab->notice == DISK_CONFLICT ? "ディスク上のファイルが変更されています（保存時に確認します）"
        : app->tab->notice == DISK_REMOVED ? "ディスク上のファイルは削除されています"
        : app->tab->notice == DISK_UNREADABLE ? "ディスク上の変更を読み込めません" : NULL;
    const bool alarming = notice && app->tab->notice != DISK_RELOADED;
    if (!alarming && app->note[0] && app->note_revision == doc->revision) notice = app->note;
    char text[sizeof(app->status)];
    int used = notice ? snprintf(text, sizeof(text), "%s　", notice) : 0;
    text[used] = '\0';
    if (errors || warnings) {
        used += snprintf(text + used, sizeof(text) - (size_t)used, "エラー %zu・警告 %zu　", errors, warnings);
    }
    if (message && (size_t)used < sizeof(text)) snprintf(text + used, sizeof(text) - (size_t)used, "%s", message);
    if (app->keep_failed) {
        snprintf(text, sizeof(text), "未保存の内容を退避できません。保存してください");
    }
    if (app->server_failed && !notice && !errors && !warnings) {
        snprintf(text, sizeof(text), "言語サーバーは停止しています");
    }
    char mode[200];
    if (keys_status(app, mode, sizeof(mode)) > 0) {
        /* The mode, or the command line that is being typed. */
        char combined[sizeof(app->status)];
        if ((app->settings.keymap == KEYMAP_VIM && vim_mode_of(app->vim) == VIM_COMMAND) || !text[0]) snprintf(combined, sizeof(combined), "%s", mode);
        else snprintf(combined, sizeof(combined), "%s　　%s", mode, text);
        memcpy(text, combined, sizeof(text));
    }
    if (generation == app->status_painted && !strcmp(text, app->status) &&
        !memcmp(&area, &app->status_area, sizeof(area))) return;
    memcpy(app->status, text, sizeof(text));
    app->status_area = area;
    app->status_painted = generation;
    const row_item item = {.text = app->status, .color = alarming || app->keep_failed ? app->theme->warning : errors ? app->theme->error : warnings ? app->theme->warning : app->theme->dim};
    rows_paint(app->list_painter, app->surface, area, 0, &item, 1, app->theme->status);
}

static void schedule_blink(app_state *app)
{
    libcocoa_watch_cancel(app->blink_timer);
    app->blink_timer = NULL;
    /* Measuring runs keep the caret still. */
    if (app->focused && !app->tree_focus && !app->bench_total) app->blink_timer = libcocoa_watch_after(BLINK, blink, app);
}

/* Only the caret's row changes, so the rest of the window is left alone. */
void blink(void *context)
{
    app_state *app = context;
    app->caret_on = !app->caret_on;
    editor_set_caret_visible(app->tab->ed, app->caret_on);
    editor_render(app->tab->ed, app->surface);
    schedule_blink(app);
}

/* The caret stays on for a while after it moved or the text changed. */
void hold_caret(app_state *app, bool restart)
{
    const document *doc = editor_document(app->tab->ed);
    const uint64_t preedit = doc->composing ? doc->preedit_selection.cursor : 0;
    if (!restart && doc->revision == app->caret_revision && doc->selection.anchor == app->caret_anchor &&
        doc->selection.cursor == app->caret_cursor && preedit == app->caret_preedit) return;
    app->caret_revision = doc->revision;
    app->caret_anchor = doc->selection.anchor;
    app->caret_cursor = doc->selection.cursor;
    app->caret_preedit = preedit;
    app->caret_on = true;
    editor_set_caret_visible(app->tab->ed, true);
    schedule_blink(app);
}

static double tab_text_width(void *context, const char *label)
{
    return rows_text_width(((app_state *)context)->list_painter, label);
}

static uint64_t mixed(uint64_t hash, const void *bytes, size_t size)
{
    for (size_t i = 0; i < size; ++i) hash = (hash ^ ((const unsigned char *)bytes)[i]) * 1099511628211u;
    return hash;
}

/* Painted again only when something it shows has changed. */
static void paint_tabs(app_state *app, uisurface_rect area)
{
    tabs_arrange(app->tabs, area.width, tab_text_width, app);
    const double offset = tabs_offset(app->tabs);
    const uint64_t generation = uisurface_get_metrics(app->surface).generation;
    uint64_t hash = mixed(14695981039346656037u, &generation, sizeof(generation));
    hash = mixed(hash, &area, sizeof(area));
    hash = mixed(hash, &offset, sizeof(offset));
    hash = mixed(hash, &app->theme, sizeof(app->theme));
    const bool lifted = app->drag == ON_TAB && app->reordering;
    hash = mixed(hash, &lifted, sizeof(lifted));
    if (lifted) hash = mixed(hash, &app->tab_float, sizeof(app->tab_float));
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        const tab *one = tabs_at(app->tabs, i);
        char label[512];
        tabs_label(app->tabs, one, label, sizeof(label));
        const char state[2] = {editor_modified(one->ed), one == app->tab};
        hash = mixed(mixed(hash, label, strlen(label) + 1), state, sizeof(state));
    }
    if (hash == app->tabs_painted) return;
    app->tabs_painted = hash;

    rows_paint(app->list_painter, app->surface, area, 0, NULL, 0, app->theme->status);
    const uisurface_rect bottom = {area.x, area.y + area.height - 1, area.width, 1};
    rows_paint(app->list_painter, app->surface, bottom, 0, NULL, 0, app->theme->separator);
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        const tab *one = tabs_at(app->tabs, i);
        const double left = one->x - offset, right = left + one->width;
        const double from = left > 0 ? left : 0, to = right < area.width ? right : area.width;
        if (to - from < 1) continue;
        const bool active = one == app->tab;
        char label[512];
        tabs_label(app->tabs, one, label, sizeof(label));
        if (lifted && one == app->dragged) {
            /* Where it will land: an empty slot, sunk below the bar. */
            const uisurface_rect slot = {area.x + from, area.y, to - from, area.height - 1};
            rows_paint(app->list_painter, app->surface, slot, 0, NULL, 0, app->theme->tree);
            if (right <= area.width) {
                const uisurface_rect edge = {area.x + right - 1, area.y, 1, area.height};
                rows_paint(app->list_painter, app->surface, edge, 0, NULL, 0, app->theme->separator);
            }
            continue;
        }
        /* A tab cut off at the right has no close button to show. */
        const row_item item = {.text = label, .indent = (float)(left - from),
                               .note = right > area.width ? NULL : editor_modified(one->ed) ? "● ×" : "×",
                               .color = active ? app->theme->foreground : app->theme->dim};
        const uisurface_rect body = {area.x + from, area.y, to - from, area.height - (active ? 0 : 1)};
        rows_paint(app->list_painter, app->surface, body, -TAB_PADDING / 2, &item, 1,
                   active ? app->theme->background : app->theme->status);
        if (right <= area.width) {
            const uisurface_rect edge = {area.x + right - 1, area.y, 1, area.height};
            rows_paint(app->list_painter, app->surface, edge, 0, NULL, 0, app->theme->separator);
        }
    }
    if (lifted) {
        /* The dragged tab, above the others and where the pointer holds it. */
        char label[512];
        tabs_label(app->tabs, app->dragged, label, sizeof(label));
        const double left = app->tab_float;
        const row_item item = {.text = label, .note = editor_modified(app->dragged->ed) ? "● ×" : "×",
                               .color = app->theme->foreground};
        const uisurface_rect body = {area.x + left, area.y, app->dragged->width, area.height};
        rows_paint(app->list_painter, app->surface, body, -TAB_PADDING / 2, &item, 1, app->theme->background);
        const uisurface_rect top = {body.x, body.y, body.width, 2};
        const uisurface_rect lefts = {body.x, body.y, 1, body.height}, rights = {body.x + body.width - 1, body.y, 1, body.height};
        rows_paint(app->list_painter, app->surface, top, 0, NULL, 0, app->theme->caret);
        rows_paint(app->list_painter, app->surface, lefts, 0, NULL, 0, app->theme->caret);
        rows_paint(app->list_painter, app->surface, rights, 0, NULL, 0, app->theme->caret);
    }
}

static void keep_due(void *context)
{
    app_state *app = context;
    keep_now(app, false);
}

void keep_now(app_state *app, bool quitting)
{
    libcocoa_watch_cancel(app->keep_timer);
    app->keep_timer = NULL;
    if (!app->keep) return;
    const bool failed = !session_write(app->keep, app->tabs,
                                       quitting && app->kept_active ? app->kept_active : app->tab,
                                       explorer_root(app->files), quitting);
    if (failed != app->keep_failed && !quitting) {
        app->keep_failed = failed;
        frame(app);
    }
}

/* Backs up shortly after a change, so that nothing is written on the way from a
 * key to the screen. A large text waits for a pause instead. */
static void schedule_keep(app_state *app)
{
    if (!app->keep || !session_stale(app->keep, app->tabs, app->tab, explorer_root(app->files))) return;
    size_t unsaved = 0;
    for (size_t i = 0; i < tabs_count(app->tabs); ++i) {
        const tab *one = tabs_at(app->tabs, i);
        if (editor_modified(one->ed)) unsaved += doc_length(editor_document(one->ed));
    }
    const bool large = unsaved > KEEP_AT_ONCE_LIMIT;
    if (app->keep_timer && !large) return;
    libcocoa_watch_cancel(app->keep_timer);
    app->keep_timer = libcocoa_watch_after(large ? KEEP_PAUSE : KEEP_DELAY, keep_due, app);
}

void frame(app_state *app)
{
    if (!app->surface) return;
    hold_caret(app, false);
    choose_highlight(app);
    schedule_analysis(app);
    schedule_disk(app);
    const layout at = arrange(app);
    const uisurface_metrics metrics = uisurface_get_metrics(app->surface);
    if ((at.status.height > 0) != app->status_visible) {
        /* The editor and the output panel take over the room, or give it up. */
        app->status_visible = at.status.height > 0;
        app->status_painted = 0;
        editor_invalidate(app->tab->ed);
        editor_invalidate(app->panel);
    }

    size_t mark_count;
    const editor_mark *marks = problems_marks(app->tab->found, &mark_count);
    editor_set_marks(app->tab->ed, marks, mark_count);
    editor_set_frame(app->tab->ed, at.editor.x, at.editor.y, at.editor.width, at.editor.height);
    editor_render(app->tab->ed, app->surface);

    const uisurface_rect popup = popup_area(app, at.editor);
    if (app->popup.width > 0 && memcmp(&popup, &app->popup, sizeof(popup))) {
        editor_invalidate(app->tab->ed); /* Uncover what the list was over. */
        editor_render(app->tab->ed, app->surface);
    }
    app->popup = popup;
    if (popup.width > 0) paint_popup(app);

    palette_set_row_height(app->box, rows_height(app->list_painter));
    palette_rect box = palette_list_area(app->box);
    if (app->box_area.height > 0 && memcmp(&box, &app->box_area, sizeof(box))) {
        editor_invalidate(app->tab->ed); /* Uncover what the list was over. */
        editor_render(app->tab->ed, app->surface);
    }
    app->box_area = box;
    if (box.height > 0) paint_box(app, box);

    if (at.tree.width > 0 && (app->tree_dirty || app->tree_painted != metrics.generation)) {
        paint_tree(app, at.tree);
        const uisurface_rect line = {at.tree.width, 0, 1, metrics.height};
        rows_paint(app->list_painter, app->surface, line, 0, NULL, 0, app->theme->separator);
        app->tree_dirty = false;
        app->tree_painted = metrics.generation;
    }
    if (at.tree.width <= 0) app->tree_bars = (scroll_area){0};
    paint_status(app, at.status, metrics.generation);
    paint_tabs(app, at.tabs);
    paint_find(app, at.find);
    palette_place(app->box, at.editor.x, at.editor.y, at.editor.width);
    if (app->panel_shown) {
        editor_set_frame(app->panel, at.panel.x, at.panel.y, at.panel.width, at.panel.height);
#ifdef IDE_GAME_PREVIEW
        if (app->preview) preview_paint(app, at.panel);
        else
#endif
        editor_render(app->panel, app->surface);
        const uisurface_rect line = {at.panel.x, at.panel.y - 1, at.panel.width, 1};
        rows_paint(app->list_painter, app->surface, line, 0, NULL, 0, app->theme->separator);
    }
    update_cursors(app, at);
    update_title(app);
    schedule_keep(app);
}

/* Repaints everything, after the layout changed. */
void relayout(app_state *app)
{
    editor_invalidate(app->tab->ed);
    editor_invalidate(app->panel);
    app->tree_dirty = true;
    app->status_painted = 0;
    app->bar_painted = 0;
    app->tabs_painted = 0;
    frame(app);
    if (app->ime) ime_context_notify_layout_changed(app->ime);
}
