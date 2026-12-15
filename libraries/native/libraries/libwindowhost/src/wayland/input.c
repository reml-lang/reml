/* 1つの seat を全窓で共有する。文字の確定と未確定文字は IME の責務。 */
#define _POSIX_C_SOURCE 200809L
#include "platform.h"
#include <windowhost/input.h>
#include <windowhost/wayland.h>
#include <linux/input-event-codes.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>
#include <wayland-client.h>
#include <xkbcommon/xkbcommon.h>

struct wh_input {
    struct wl_surface *surface;
    wh_input_callbacks callbacks;
    wh_key_release release;
    void (*invalidate)(void *);
    void *data;
    bool first;
    struct wh_input *next;
};

static struct {
    struct wl_registry *registry;
    uint32_t name;
    uint32_t manager, version;
    struct wl_seat *seat;
    struct wl_keyboard *keyboard;
    struct wl_pointer *pointer;
    struct xkb_state *keys;
    wh_input *windows, *focus, *hover;
    double x, y;
    unsigned held;
    uint64_t revision;
} input;

static wh_input *locate(struct wl_surface *surface)
{
    for (wh_input *i = input.windows; i; i = i->next)
        if (i->surface == surface) return i;
    return NULL;
}

static void focus(wh_input *next)
{
    wh_input *old = input.focus;
    if (next == old) return;
    input.focus = next;
    /* 最初のクリックの後でキーボードが入ってもドラッグを保つ。 */
    if (old && input.hover == old) input.held = 0;
    if (old && old->callbacks.focus) old->callbacks.focus(old->data,false);
    if (next && input.focus == next && next->callbacks.focus)
        next->callbacks.focus(next->data,true);
}

static void keymap(void *data, struct wl_keyboard *device, uint32_t format, int fd, uint32_t size)
{
    (void)data; (void)device;
    xkb_state_unref(input.keys);
    input.keys = NULL;
    if (format == WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1 && size > 1) {
        char *text = mmap(NULL,size,PROT_READ,MAP_PRIVATE,fd,0);
        if (text != MAP_FAILED) {
            struct xkb_context *ctx = xkb_context_new(XKB_CONTEXT_NO_FLAGS);
            if (ctx) {
                struct xkb_keymap *map = xkb_keymap_new_from_buffer(ctx,text,size - 1,
                    XKB_KEYMAP_FORMAT_TEXT_V1,XKB_KEYMAP_COMPILE_NO_FLAGS);
                if (map) {
                    input.keys = xkb_state_new(map);
                    xkb_keymap_unref(map);
                }
                xkb_context_unref(ctx);
            }
            munmap(text,size);
        }
    }
    close(fd);
}

static void keyboard_enter(void *data, struct wl_keyboard *device, uint32_t serial,
                           struct wl_surface *surface, struct wl_array *keys)
{
    (void)data; (void)device; (void)serial; (void)keys;
    /* 別窓から持ち越したキーには新たな押下を発生させない。 */
    focus(locate(surface));
}
static void keyboard_leave(void *data, struct wl_keyboard *device, uint32_t serial,
                           struct wl_surface *surface)
{
    (void)data; (void)device; (void)serial;
    if (input.focus && input.focus->surface == surface) focus(NULL);
}
static void modifiers(void *data, struct wl_keyboard *device, uint32_t serial,
                      uint32_t depressed, uint32_t latched, uint32_t locked, uint32_t group)
{
    (void)data; (void)device; (void)serial;
    if (input.keys) xkb_state_update_mask(input.keys,depressed,latched,locked,0,0,group);
}
static unsigned mods(void)
{
    unsigned result = 0;
    const char *names[] = {XKB_MOD_NAME_SHIFT,XKB_MOD_NAME_CTRL,XKB_MOD_NAME_ALT,XKB_MOD_NAME_LOGO};
    if (input.keys) for (unsigned i=0; i<4; ++i)
        if (xkb_state_mod_name_is_active(input.keys,names[i],XKB_STATE_MODS_EFFECTIVE)>0)
            result |= 1u << i;
    return result;
}

static wh_command command(xkb_keysym_t sym, unsigned mod)
{
    if (mod & (WH_MOD_ALT | WH_MOD_SUPER)) return WH_COMMAND_NONE;
    bool ctrl = mod & WH_MOD_CONTROL;
    bool shift = mod & WH_MOD_SHIFT;
    switch (sym) {
    case XKB_KEY_Left: return ctrl ? WH_COMMAND_MOVE_WORD_LEFT : WH_COMMAND_MOVE_LEFT;
    case XKB_KEY_Right: return ctrl ? WH_COMMAND_MOVE_WORD_RIGHT : WH_COMMAND_MOVE_RIGHT;
    case XKB_KEY_Up: return WH_COMMAND_MOVE_UP;
    case XKB_KEY_Down: return WH_COMMAND_MOVE_DOWN;
    case XKB_KEY_Home: return ctrl ? WH_COMMAND_MOVE_DOCUMENT_START : WH_COMMAND_MOVE_LINE_START;
    case XKB_KEY_End: return ctrl ? WH_COMMAND_MOVE_DOCUMENT_END : WH_COMMAND_MOVE_LINE_END;
    case XKB_KEY_Page_Up: return WH_COMMAND_PAGE_UP;
    case XKB_KEY_Page_Down: return WH_COMMAND_PAGE_DOWN;
    case XKB_KEY_Tab: return shift ? WH_COMMAND_BACKTAB : WH_COMMAND_TAB;
    case XKB_KEY_BackSpace: return ctrl ? WH_COMMAND_DELETE_WORD_BACKWARD : WH_COMMAND_DELETE_BACKWARD;
    case XKB_KEY_Delete: return ctrl ? WH_COMMAND_DELETE_WORD_FORWARD : WH_COMMAND_DELETE_FORWARD;
    case XKB_KEY_Escape: return WH_COMMAND_CANCEL;
    case XKB_KEY_Return: case XKB_KEY_KP_Enter: return WH_COMMAND_NEWLINE;
    }
    if (ctrl) switch (sym) {
    case XKB_KEY_a: return WH_COMMAND_SELECT_ALL;
    case XKB_KEY_x: return WH_COMMAND_CUT;
    case XKB_KEY_c: return WH_COMMAND_COPY;
    case XKB_KEY_v: return WH_COMMAND_PASTE;
    case XKB_KEY_y: return WH_COMMAND_REDO;
    case XKB_KEY_z: return shift ? WH_COMMAND_REDO : WH_COMMAND_UNDO;
    }
    return WH_COMMAND_NONE;
}

static void key(void *data, struct wl_keyboard *device, uint32_t serial,
                uint32_t time, uint32_t code, uint32_t state)
{
    (void)data; (void)device; (void)serial; (void)time;
    wh_input *i = input.focus;
    if (!i || code > UINT16_MAX) return;
    xkb_keysym_t sym = XKB_KEY_NoSymbol;
    char text[16] = {0};
    if (input.keys) {
        /* Wayland では evdev の番号に8を足して XKB に渡す。 */
        const xkb_keysym_t *symbols;
        xkb_layout_index_t layout = xkb_state_key_get_layout(input.keys,code+8);
        if (layout != XKB_LAYOUT_INVALID && xkb_keymap_key_get_syms_by_level(
                xkb_state_get_keymap(input.keys),code+8,layout,0,&symbols)==1) {
            sym = symbols[0];
            if (xkb_keysym_to_utf8(sym,text,sizeof(text))<0) text[0] = 0;
        }
    }
    wh_key event = {(uint16_t)code,mods(),text,false};
    if (state == WL_KEYBOARD_KEY_STATE_RELEASED) {
        if (i->release) i->release(i->data,&event);
        return;
    }
    uint64_t revision = input.revision;
    bool first = i->first;
    if (first && i->callbacks.key && i->callbacks.key(i->data,&event)) return;
    /* コールバック内で入力を破棄したときは次の通知を送らない。 */
    if (revision != input.revision || i != input.focus) return;
    wh_command cmd = command(sym,event.modifiers);
    if (cmd != WH_COMMAND_NONE && i->callbacks.command &&
        i->callbacks.command(i->data,cmd,(event.modifiers & WH_MOD_SHIFT)!=0)) return;
    if (!first && revision == input.revision && i == input.focus && i->callbacks.key)
        i->callbacks.key(i->data,&event);
}
static const struct wl_keyboard_listener keyboard_events = {
    .keymap=keymap,.enter=keyboard_enter,.leave=keyboard_leave,.key=key,.modifiers=modifiers
};

static void pointer_enter(void *data, struct wl_pointer *p, uint32_t serial,
                          struct wl_surface *s, wl_fixed_t x, wl_fixed_t y)
{
    (void)data; (void)p; (void)serial;
    input.hover = locate(s);
    input.x = wl_fixed_to_double(x);
    input.y = wl_fixed_to_double(y);
    input.held = 0;
}
static void pointer_leave(void *data, struct wl_pointer *p, uint32_t serial, struct wl_surface *s)
{
    (void)data; (void)p; (void)serial; (void)s;
    input.hover = NULL;
    input.held = 0;
}
static void send_pointer(wh_pointer_kind kind, wh_pointer_button button)
{
    wh_input *i = input.hover;
    wh_pointer event = {kind,input.x,input.y,mods(),1,button};
    if (i && i->callbacks.pointer) i->callbacks.pointer(i->data,&event);
}
static void motion(void *data, struct wl_pointer *p, uint32_t time, wl_fixed_t x, wl_fixed_t y)
{
    (void)data; (void)p; (void)time;
    input.x = wl_fixed_to_double(x);
    input.y = wl_fixed_to_double(y);
    for (unsigned b=0; b<3; ++b)
        if (input.held & (1u<<b)) send_pointer(WH_POINTER_DRAG,(wh_pointer_button)b);
}
static void button(void *data, struct wl_pointer *p, uint32_t serial,
                   uint32_t time, uint32_t code, uint32_t state)
{
    (void)data; (void)p; (void)serial; (void)time;
    if (!input.hover) return;
    wh_pointer_button b;
    switch (code) {
    case BTN_LEFT: b=WH_BUTTON_PRIMARY; break;
    case BTN_RIGHT: b=WH_BUTTON_SECONDARY; break;
    case BTN_MIDDLE: b=WH_BUTTON_MIDDLE; break;
    default: return;
    }
    if (state == WL_POINTER_BUTTON_STATE_PRESSED) {
        input.held |= 1u<<b;
        send_pointer(WH_POINTER_DOWN,b);
    } else if (input.held & (1u<<b)) {
        input.held &= ~(1u<<b);
        send_pointer(WH_POINTER_UP,b);
    }
}
static void axis(void *data, struct wl_pointer *p, uint32_t time, uint32_t direction, wl_fixed_t delta)
{
    (void)data; (void)p; (void)time;
    wh_input *i = input.hover;
    if (!i || !i->callbacks.scroll) return;
    wh_scroll event = {input.x,input.y,0,0,true,mods()};
    if (direction == WL_POINTER_AXIS_VERTICAL_SCROLL) event.delta_y = -wl_fixed_to_double(delta);
    else event.delta_x = -wl_fixed_to_double(delta);
    i->callbacks.scroll(i->data,&event);
}
static const struct wl_pointer_listener pointer_events = {
    .enter=pointer_enter,.leave=pointer_leave,.motion=motion,.button=button,.axis=axis
};

static void capabilities(void *data, struct wl_seat *seat, uint32_t flags)
{
    (void)data;
    if (!(flags & WL_SEAT_CAPABILITY_POINTER) && input.pointer) {
        wl_pointer_release(input.pointer);
        input.pointer = NULL;
        pointer_leave(NULL,NULL,0,NULL);
    } else if ((flags & WL_SEAT_CAPABILITY_POINTER) && !input.pointer) {
        input.pointer = wl_seat_get_pointer(seat);
        if (input.pointer) wl_pointer_add_listener(input.pointer,&pointer_events,NULL);
    }
    if (!(flags & WL_SEAT_CAPABILITY_KEYBOARD) && input.keyboard) {
        wl_keyboard_release(input.keyboard);
        input.keyboard = NULL;
        xkb_state_unref(input.keys);
        input.keys = NULL;
        focus(NULL);
    } else if ((flags & WL_SEAT_CAPABILITY_KEYBOARD) && !input.keyboard) {
        input.keyboard = wl_seat_get_keyboard(seat);
        if (input.keyboard) wl_keyboard_add_listener(input.keyboard,&keyboard_events,NULL);
    }
}
static void seat_name(void *data, struct wl_seat *seat, const char *name)
{ (void)data; (void)seat; (void)name; }

static const struct wl_seat_listener seat_events = {.capabilities=capabilities,.name=seat_name};
static void invalidate_text(wh_input *i)
{
    void (*notify)(void *) = i->invalidate;
    i->invalidate = NULL;
    if (notify) notify(i->data);
}

wh_result wh_wayland_text_input(wh_input *i, void (*invalidate)(void *), wh_wayland_text *out)
{
    if (!i || !invalidate || !out) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    if (!input.seat || !input.version) return WH_INVALID_STATE;
    if (i->invalidate && i->invalidate != invalidate) return WH_BUSY;
    i->invalidate = invalidate;
    *out = (wh_wayland_text){input.registry,input.manager,input.version,input.seat,i->surface};
    return WH_OK;
}

static void found(void *data, struct wl_registry *r, uint32_t name, const char *type, uint32_t version)
{
    (void)data;
    if (!strcmp(type,"zwp_text_input_manager_v3") && !input.version) {
        input.manager = name;
        input.version = version;
        return;
    }
    if (strcmp(type,"wl_seat") || input.seat || version < 3) return;
    input.seat = wl_registry_bind(r,name,&wl_seat_interface,3);
    input.name = name;
    if (input.seat) wl_seat_add_listener(input.seat,&seat_events,NULL);
}
static void removed(void *data, struct wl_registry *r, uint32_t name)
{
    (void)data; (void)r;
    if (input.version && input.manager == name) {
        input.version = 0;
        for (wh_input *i=input.windows; i; i=i->next) invalidate_text(i);
        return;
    }
    if (!input.seat || input.name != name) return;
    struct wl_seat *seat = input.seat;
    input.seat = NULL;
    for (wh_input *i=input.windows; i; i=i->next) invalidate_text(i);
    capabilities(NULL,seat,0);
    wl_seat_destroy(seat);
}
static const struct wl_registry_listener registry_events = {.global=found,.global_remove=removed};

wh_result wh_input_create(wh_window *window, const wh_input_callbacks *callbacks, void *data, wh_input **out)
{
    if (!window || !callbacks || !out) return WH_INVALID_ARGUMENT;
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    struct wl_surface *surface = wh_wayland_surface(window);
    if (!surface) return WH_INVALID_STATE;
    if (locate(surface)) return WH_BUSY;
    wh_input *i = calloc(1,sizeof(*i));
    if (!i) return WH_OUT_OF_MEMORY;
    if (!input.registry) {
        input.registry = wl_display_get_registry(wh_wayland_display());
        if (!input.registry || wl_registry_add_listener(input.registry,&registry_events,NULL)<0) {
            if (input.registry) wl_registry_destroy(input.registry);
            input.registry = NULL;
            free(i);
            return WH_PLATFORM_ERROR;
        }
    }
    *i = (wh_input){.surface=surface,.callbacks=*callbacks,.data=data,.next=input.windows};
    input.windows = i;
    *out = i;
    return WH_OK;
}

void wh_input_destroy(wh_input *i)
{
    if (!i || !wh_platform_is_ui_thread()) return;
    wh_input **slot = &input.windows;
    while (*slot && *slot!=i) slot = &(*slot)->next;
    if (!*slot) return;
    *slot = i->next;
    ++input.revision;
    if (input.focus==i) input.focus = NULL;
    if (input.hover==i) pointer_leave(NULL,NULL,0,NULL);
    invalidate_text(i);
    free(i);
    if (!input.windows) {
        removed(NULL,NULL,input.name);
        input.version = 0;
        wl_registry_destroy(input.registry);
        input.registry = NULL;
    }
}
static wh_result valid(wh_input *i)
{
    if (!wh_platform_is_ui_thread()) return WH_WRONG_THREAD;
    return i ? WH_OK : WH_INVALID_ARGUMENT;
}
wh_result wh_input_take_focus(wh_input *i)
{
    wh_result status = valid(i);
    return status!=WH_OK ? status : input.focus==i ? WH_OK : WH_INVALID_STATE;
}
wh_result wh_input_set_key_priority(wh_input *i, bool first)
{
    wh_result status = valid(i);
    if (status==WH_OK) i->first = first;
    return status;
}
wh_result wh_input_set_key_release(wh_input *i, wh_key_release release)
{
    wh_result status = valid(i);
    if (status==WH_OK) i->release = release;
    return status;
}
wh_result wh_input_set_key_repeat(wh_input *i, double delay, double interval)
{
    wh_result status = valid(i);
    return status!=WH_OK ? status : delay==0 && interval==0 ? WH_OK : WH_INVALID_ARGUMENT;
}
wh_result wh_input_set_cursor_areas(wh_input *i, const wh_cursor_area *areas, size_t count)
{
    (void)areas;
    wh_result status = valid(i);
    return status!=WH_OK ? status : count==0 ? WH_OK : WH_INVALID_ARGUMENT;
}
