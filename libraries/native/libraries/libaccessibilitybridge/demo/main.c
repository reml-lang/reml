#include <accessibilitybridge/macos.h>
#include <libcocoa/canvas.h>
#include <libcocoa/interface.h>
#include <libcocoa/windows.h>
#include <stdlib.h>
#include <string.h>

enum {
    ROOT = 1, TREE, PROJECT, SEQUENCE, SHOW, DETAILS, MENU, UNAVAILABLE, INCLUDE, SORT, SORT_MENU, BY_NAME
};

typedef struct {
    libcocoa_ref window, canvas;
    ab_bridge *bridge;
    ab_macos *adapter;
    ab_id selected, focus, down, menu_origin;
    double width, height;
    bool expanded, details, menu_open, sub_open, use_accesskit;
} demo;

static void publish(demo *app)
{
    const unsigned expanded = app->expanded ? AB_EXPANDED : 0;
    const unsigned checked = app->details ? AB_CHECKED : 0;
    const ab_node nodes[] = {
        {ROOT, 0, "Project workspace", AB_GROUP, {0, 0, app->width, app->height}, 0, 0},
        {TREE, ROOT, "Project Tree", AB_TREE, {20, 48, 380, 85}, 0, 0},
        {PROJECT, TREE, "Demo Project", AB_TREE_ROW, {24, 54, 368, 31},
            expanded | (app->selected == PROJECT ? AB_SELECTED : 0), AB_FOCUS | AB_SELECT | AB_EXPAND | AB_COLLAPSE | AB_SHOW_MENU},
        {SEQUENCE, PROJECT, "Sequence", AB_TREE_ROW, {45, 86, 340, 31},
            (app->expanded ? 0 : AB_HIDDEN) | (app->selected == SEQUENCE ? AB_SELECTED : 0), AB_FOCUS | AB_SELECT},
        {SHOW, ROOT, "Open Row Menu", AB_BUTTON, {20, 137, 150, 30}, 0, AB_FOCUS | AB_PRESS | AB_SHOW_MENU},
        {DETAILS, ROOT, "Show details", AB_CHECKBOX, {186, 137, 160, 30}, checked, AB_FOCUS | AB_PRESS},
        {MENU, ROOT, "Row actions", AB_MENU, {20, 184, 210, 103}, app->menu_open ? AB_EXPANDED : AB_HIDDEN, 0},
        {UNAVAILABLE, MENU, "Delete unavailable", AB_MENU_ITEM, {26, 190, 198, 27}, AB_DISABLED, AB_PRESS},
        {INCLUDE, MENU, "Include details", AB_MENU_ITEM, {26, 222, 198, 27},
            checked | AB_CHECKABLE, AB_PRESS | AB_FOCUS},
        {SORT, MENU, "Sort options", AB_MENU_ITEM, {26, 254, 198, 27},
            app->sub_open ? AB_EXPANDED : 0, AB_PRESS | AB_FOCUS | AB_EXPAND | AB_COLLAPSE | AB_SHOW_MENU},
        {SORT_MENU, SORT, "Sort", AB_MENU, {235, 248, 154, 44}, app->sub_open ? AB_EXPANDED : AB_HIDDEN, 0},
        {BY_NAME, SORT_MENU, "By name", AB_MENU_ITEM, {241, 254, 142, 31}, 0, AB_PRESS | AB_FOCUS},
    };
    if (ab_replace(app->bridge, nodes, sizeof(nodes) / sizeof(*nodes), ROOT, app->focus) != AB_OK) abort();
    libcocoa_canvas_redraw(app->canvas);
}

static void open_menu(demo *app, ab_id origin)
{
    app->menu_origin = origin;
    app->menu_open = true;
    app->sub_open = false;
    app->focus = INCLUDE;
}

static void close_menu(demo *app)
{
    if (app->sub_open) {
        app->sub_open = false;
        app->focus = SORT;
    } else if (app->menu_open) {
        app->menu_open = false;
        app->focus = app->menu_origin;
    }
}

static bool action(void *opaque, ab_id id, ab_action verb)
{
    demo *app = opaque;
    switch (verb) {
        case AB_FOCUS: app->focus = id; break;
        case AB_SELECT: app->selected = app->focus = id; break;
        case AB_EXPAND: case AB_COLLAPSE:
            if (id == PROJECT) {
                app->expanded = verb == AB_EXPAND;
                if (!app->expanded && app->focus == SEQUENCE) app->focus = PROJECT;
            } else {
                app->sub_open = verb == AB_EXPAND;
                app->focus = app->sub_open ? BY_NAME : SORT;
            }
            break;
        case AB_SHOW_MENU: case AB_PRESS:
            if (id == SHOW || id == PROJECT) open_menu(app, id == SHOW ? PROJECT : id);
            else if (id == SORT) {
                app->sub_open = true;
                app->focus = BY_NAME;
            } else if (id == BY_NAME) {
                close_menu(app);
                close_menu(app);
            } else if (id == DETAILS || id == INCLUDE) {
                app->details = !app->details;
                if (id == INCLUDE) close_menu(app);
            } else return false;
            break;
    }
    publish(app);
    return true;
}

static void fill(libcocoa_drawing_ref drawing, libcocoa_drawing_rect box, uint32_t color)
{
    libcocoa_drawing_begin(drawing, box, color, 1);
    libcocoa_drawing_rectangle(drawing, box, false);
    libcocoa_drawing_end(drawing);
}

static void draw(void *opaque, libcocoa_drawing_ref drawing, libcocoa_drawing_rect dirty)
{
    const demo *app = opaque;
    fill(drawing, dirty, 0xffeef2f6);
    libcocoa_drawing_text((libcocoa_drawing_rect){20, 12, 350, 28}, "Project Tree", NULL, 20, 0xff182637, false);
    for (size_t i = 0; i < ab_count(app->bridge); ++i) {
        const ab_node *node = ab_node_at(app->bridge, i);
        if (node->id == ROOT || !ab_visible(app->bridge, node->id)) continue;
        const ab_rect b = node->bounds;
        const libcocoa_drawing_rect area = {b.x, b.y, b.width, b.height};
        if (node->role == AB_MENU || node->role == AB_TREE) {
            fill(drawing, area, 0xffd8e0ea);
            continue;
        }
        const uint32_t color = node->id == app->focus ? 0xffb7d3fa :
            node->state & AB_SELECTED ? 0xffd0e3fa : 0xfffbfcfe;
        fill(drawing, area, color);
        libcocoa_drawing_text((libcocoa_drawing_rect){b.x + 8, b.y, b.width - 8, b.height},
            node->name, NULL, 14, node->state & AB_DISABLED ? 0xff59636d : 0xff182637, false);
        if (node->state & AB_CHECKED)
            libcocoa_drawing_text((libcocoa_drawing_rect){b.x + b.width - 28, b.y, 20, b.height}, "✓",
                                  NULL, 16, 0xff174981, true);
    }
}

static void size(void *opaque, double width, double height)
{
    demo *app = opaque;
    if (app->width == width && app->height == height) return;
    app->width = width;
    app->height = height;
    if (app->bridge) publish(app);
}

static void focus(void *opaque, bool gained) { ab_macos_focus(((demo *)opaque)->adapter, gained); }

static void pointer(void *opaque, libcocoa_pointer_event event, double x, double y)
{
    demo *app = opaque;
    if (event == LIBCOCOA_POINTER_DOWN) app->down = ab_hit(app->bridge, x, y);
    if (event != LIBCOCOA_POINTER_UP) return;
    const ab_id hit = ab_hit(app->bridge, x, y);
    if (hit && hit == app->down) {
        const ab_node *node = ab_find(app->bridge, hit);
        if (node->actions & AB_PRESS) ab_request(app->bridge, hit, AB_PRESS);
        else if (node->actions & AB_SELECT) ab_request(app->bridge, hit, AB_SELECT);
    }
    app->down = 0;
}

static bool key(void *opaque, libcocoa_key key, bool down, bool shift, bool modified, bool repeat)
{
    demo *app = opaque;
    if (!down || modified || repeat) return false;
    if (key == LIBCOCOA_KEY_ESCAPE && app->menu_open) {
        close_menu(app);
        publish(app);
        return true;
    }
    if (key == LIBCOCOA_KEY_TAB) {
        const ab_id base[] = {PROJECT, SHOW, DETAILS};
        const ab_id menu[] = {INCLUDE, SORT, BY_NAME};
        const ab_id *order = app->menu_open ? menu : base;
        const size_t count = app->menu_open && !app->sub_open ? 2 : 3;
        size_t current = 0;
        while (current < count && order[current] != app->focus) ++current;
        const size_t next = current == count ? 0 : (current + (shift ? count - 1 : 1)) % count;
        return ab_request(app->bridge, order[next], AB_FOCUS) == AB_OK;
    }
    if (key == LIBCOCOA_KEY_RIGHT && app->focus == PROJECT)
        return ab_request(app->bridge, PROJECT, AB_EXPAND) == AB_OK;
    if (key == LIBCOCOA_KEY_LEFT && app->focus == PROJECT)
        return ab_request(app->bridge, PROJECT, AB_COLLAPSE) == AB_OK;
    if (key == LIBCOCOA_KEY_DOWN && app->expanded && app->focus == PROJECT)
        return ab_request(app->bridge, SEQUENCE, AB_SELECT) == AB_OK;
    if (key == LIBCOCOA_KEY_UP && app->focus == SEQUENCE)
        return ab_request(app->bridge, PROJECT, AB_SELECT) == AB_OK;
    if (key == LIBCOCOA_KEY_SPACE || key == LIBCOCOA_KEY_ENTER) {
        const ab_node *node = ab_find(app->bridge, app->focus);
        const ab_action verb = node->actions & AB_PRESS ? AB_PRESS : AB_SHOW_MENU;
        return ab_request(app->bridge, app->focus, verb) == AB_OK;
    }
    return false;
}

static void start(void *opaque)
{
    demo *app = opaque;
    static const libcocoa_canvas_callbacks callbacks = {
        .resize = size, .draw = draw, .pointer = pointer, .key = key, .focus = focus,
    };
    app->bridge = ab_create(action, app);
    app->selected = app->focus = PROJECT;
    app->width = 420;
    app->height = 320;
    app->expanded = true;
    app->details = true;
    if (!app->bridge) exit(EXIT_FAILURE);
    app->window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, app->width, app->height, "Accessibility Bridge");
    app->canvas = libcocoa_canvas_create(app->width, app->height, &callbacks, app);
    if (!app->window || !app->canvas) exit(EXIT_FAILURE);
    publish(app);
    libcocoa_window_set_content(app->window, app->canvas);
    app->adapter = app->use_accesskit ? ab_macos_attach(app->bridge, app->canvas, false)
                                     : ab_macos_attach_canvas(app->bridge, app->canvas, false);
    if (!app->adapter) exit(EXIT_FAILURE);
    libcocoa_window_minimum(app->window, 420, 320);
    libcocoa_window_center(app->window);
    libcocoa_window_focus(app->window);
    libcocoa_canvas_take_focus(app->canvas);
    ab_macos_focus(app->adapter, libcocoa_canvas_focused(app->canvas));
}

static void stop(void *opaque)
{
    demo *app = opaque;
    ab_macos_detach(app->adapter);
    app->adapter = NULL;
    libcocoa_canvas_invalidate(app->canvas);
    ab_destroy(app->bridge);
    libcocoa_release(app->canvas);
    libcocoa_release(app->window);
}

int main(int argc, char **argv)
{
    demo app = {.use_accesskit = argc > 1 && !strcmp(argv[1], "--accesskit")};
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit Accessibility Bridge", .quit_after_last_window = true,
        .start = start, .shutdown = stop, .context = &app,
    };
    libcocoa_application_run(&callbacks);
}
