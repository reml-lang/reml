/* 物理機器のない環境で、Wayland のコールバックから先を独立して検査する。 */
#include "../src/wayland/input.c"
#include <stdio.h>
#define CHECK(x) do { if (!(x)) { fprintf(stderr,"%d: %s\n",__LINE__,#x); exit(1); } } while (0)
static int presses, releases, commands, moves, wheels, changes;
static int invalidations;
static void invalidate(void *data)
{
    CHECK(data == &changes);
    ++invalidations;
}
static void unexpected(void *data) { (void)data; CHECK(false); }
static bool pressed(void *data, const wh_key *e)
{
    (void)data;
    CHECK(!e->repeat);
    if (e->native_code == KEY_C) {
        CHECK((e->modifiers & WH_MOD_CONTROL) && !strcmp(e->characters,"c"));
    } else CHECK(e->native_code == KEY_LEFT);
    ++presses;
    return true;
}
static void released(void *data, const wh_key *e)
{
    (void)data;
    CHECK(e->native_code == KEY_C);
    ++releases;
}
static bool edit(void *data, wh_command intent, bool extend)
{
    (void)data;
    CHECK(intent == WH_COMMAND_MOVE_LEFT && extend);
    ++commands;
    return true;
}
static void pointer(void *data, const wh_pointer *e)
{
    (void)data;
    CHECK(e->button==WH_BUTTON_PRIMARY && e->kind==(wh_pointer_kind)moves);
    CHECK(e->x==(moves ? 20.5 : 10.25) && e->y==6);
    ++moves;
}
static void scroll(void *data, const wh_scroll *e)
{
    (void)data;
    CHECK(e->precise && e->delta_y==-2 && e->x==20.5);
    ++wheels;
}
static void focused(void *data, bool active)
{
    CHECK(data==&changes);
    CHECK(active == (changes%2==0));
    ++changes;
}
int main(void)
{
    struct xkb_context *ctx=xkb_context_new(XKB_CONTEXT_NO_FLAGS);
    CHECK(ctx);
    struct xkb_rule_names names={.layout="us"};
    struct xkb_keymap *map=xkb_keymap_new_from_names(ctx,&names,XKB_KEYMAP_COMPILE_NO_FLAGS);
    CHECK(map);
    char *text=xkb_keymap_get_as_string(map,XKB_KEYMAP_FORMAT_TEXT_V1);
    FILE *f=tmpfile();
    CHECK(f && text);
    size_t n=strlen(text)+1;
    CHECK(fwrite(text,1,n,f)==n && !fflush(f));
    keyboard_events.keymap(NULL,NULL,WL_KEYBOARD_KEYMAP_FORMAT_XKB_V1,dup(fileno(f)),(uint32_t)n);
    CHECK(input.keys);
    fclose(f);
    free(text);
    struct wl_surface *surface=(void *)&changes;
    wh_input other={.surface=(void *)&presses};
    wh_input *i=calloc(1,sizeof(*i));
    CHECK(i);
    *i=(wh_input){.surface=surface,.callbacks={pressed,edit,pointer,scroll,focused},.data=&changes,.next=&other};
    input.windows=i;
    CHECK(wh_input_take_focus(i)==WH_INVALID_STATE);
    keyboard_events.enter(NULL,NULL,0,surface,NULL);
    CHECK(wh_input_take_focus(i)==WH_OK);
    CHECK(wh_input_set_key_release(i,released)==WH_OK);
    uint32_t shift=1u<<xkb_keymap_mod_get_index(map,XKB_MOD_NAME_SHIFT);
    uint32_t ctrl=1u<<xkb_keymap_mod_get_index(map,XKB_MOD_NAME_CTRL);
    keyboard_events.modifiers(NULL,NULL,0,shift,0,0,0);
    keyboard_events.key(NULL,NULL,0,0,KEY_LEFT,WL_KEYBOARD_KEY_STATE_PRESSED);
    CHECK(commands==1 && presses==0);
    CHECK(wh_input_set_key_priority(i,true)==WH_OK);
    keyboard_events.key(NULL,NULL,0,0,KEY_LEFT,WL_KEYBOARD_KEY_STATE_PRESSED);
    keyboard_events.modifiers(NULL,NULL,0,ctrl,0,0,0);
    keyboard_events.key(NULL,NULL,0,0,KEY_C,WL_KEYBOARD_KEY_STATE_PRESSED);
    keyboard_events.key(NULL,NULL,0,0,KEY_C,WL_KEYBOARD_KEY_STATE_RELEASED);
    CHECK(presses==2 && commands==1 && releases==1);
    keyboard_events.leave(NULL,NULL,0,surface);
    pointer_events.enter(NULL,NULL,1,surface,wl_fixed_from_double(10.25),wl_fixed_from_int(6));
    pointer_events.button(NULL,NULL,1,0,BTN_LEFT,WL_POINTER_BUTTON_STATE_PRESSED);
    keyboard_events.enter(NULL,NULL,1,surface,NULL);
    pointer_events.motion(NULL,NULL,1,wl_fixed_from_double(20.5),wl_fixed_from_int(6));
    pointer_events.button(NULL,NULL,1,2,BTN_LEFT,WL_POINTER_BUTTON_STATE_RELEASED);
    pointer_events.axis(NULL,NULL,2,WL_POINTER_AXIS_VERTICAL_SCROLL,wl_fixed_from_int(2));
    CHECK(moves==3 && wheels==1);
    keyboard_events.leave(NULL,NULL,1,surface);
    keyboard_events.key(NULL,NULL,0,0,KEY_C,WL_KEYBOARD_KEY_STATE_PRESSED);
    CHECK(changes==4 && presses==2);
    wh_wayland_text text_input;
    CHECK(wh_wayland_text_input(i,NULL,&text_input)==WH_INVALID_ARGUMENT);
    CHECK(wh_wayland_text_input(i,invalidate,&text_input)==WH_INVALID_STATE);
    input.registry=(void *)&releases;
    input.seat=(void *)&commands;
    found(NULL,input.registry,42,"zwp_text_input_manager_v3",1);
    CHECK(wh_wayland_text_input(i,invalidate,&text_input)==WH_OK);
    CHECK(text_input.name==42 && text_input.version==1 && text_input.surface==surface &&
          text_input.registry==input.registry && text_input.seat==input.seat);
    CHECK(wh_wayland_text_input(i,unexpected,&text_input)==WH_BUSY);
    removed(NULL,input.registry,41);
    CHECK(invalidations==0);
    removed(NULL,input.registry,42);
    CHECK(invalidations==1 && wh_wayland_text_input(i,invalidate,&text_input)==WH_INVALID_STATE);
    found(NULL,input.registry,43,"zwp_text_input_manager_v3",1);
    CHECK(wh_wayland_text_input(i,invalidate,&text_input)==WH_OK && text_input.name==43);
    wh_input_destroy(i);
    CHECK(invalidations==2);
    CHECK(!input.focus && !input.hover && input.windows==&other);
    xkb_state_unref(input.keys);
    xkb_keymap_unref(map);
    xkb_context_unref(ctx);
    return 0;
}
