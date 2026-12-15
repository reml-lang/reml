#include "app_state.h"
#include "app_services.h"

static const char sample[] =
    "// Reml IDE\n"
    "// この欄は IME で入力できます。\n"
    "\n"
    "let answer = 42\n"
    "\n"
    "日本語の行: いろはにほへと、ちりぬるを。\n"
    "混在: abc あいう 漢字 😀 👨‍👩‍👧 é\n";

/* Measuring and checking runs: --bench, --type-test, --snapshot and --window-snapshot. */

/* Milliseconds since the kernel started this process. */
static double process_age_ms(void)
{
    int name[] = {CTL_KERN, KERN_PROC, KERN_PROC_PID, getpid()};
    struct kinfo_proc info;
    size_t size = sizeof(info);
    struct timeval now;
    if (sysctl(name, 4, &info, &size, NULL, 0) || gettimeofday(&now, NULL)) return -1;
    return (double)(now.tv_sec - info.kp_proc.p_starttime.tv_sec) * 1000 +
           (double)(now.tv_usec - info.kp_proc.p_starttime.tv_usec) / 1000;
}

static int ascending(const void *left, const void *right)
{
    const double a = *(const double *)left, b = *(const double *)right;
    return (a > b) - (a < b);
}

static void report(const char *name, double *samples, int count)
{
    if (!count) return;
    qsort(samples, (size_t)count, sizeof(*samples), ascending);
    printf("%s_ms n=%d p50=%.3f p95=%.3f p99=%.3f max=%.3f\n", name, count, samples[count / 2],
           samples[count * 95 / 100], samples[count * 99 / 100], samples[count - 1]);
}

/* One edit per run loop turn, from the editor call to the committed frame.
 * Native event delivery and the input method itself are outside this span. */
static void bench_step(void *context)
{
    app_state *app = context;
    uisurface_macos_stats before = {0}, after = {0};
    uisurface_macos_get_stats(app->surface, &before);
    const int step = app->bench_done;
    const bool composing = step >= app->bench_total;
    if (app->bench_pace_ms) usleep((useconds_t)app->bench_pace_ms * 1000);
    const double start = now_ms();
    if (!composing) {
        if (step % 40 < 20) editor_insert(app->tab->ed, "a", 1);
        else editor_command(app->tab->ed, WH_COMMAND_DELETE_BACKWARD, false);
        frame(app);
    } else {
        static const char *readings[] = {"に", "にほ", "にほん", "にほんご", "日本語"};
        const document *doc = editor_document(app->tab->ed);
        const char *reading = readings[step % 5];
        const size_t length = strlen(reading);
        const uint64_t at = doc->composing ? doc->replacement.start : doc->selection.cursor;
        const ime_edit edit = {.type = IME_EDIT_SET_PREEDIT, .data.preedit = {
            .text = {reading, length}, .replacement = {at, at}, .selection = {length, length},
            .selection_visible = 1}};
        const ime_transaction transaction = {doc->revision, &edit, 1};
        const ime_client client = editor_ime_client(app->tab->ed);
        uint64_t revision;
        client.apply_transaction(client.userdata, &transaction, &revision);
    }
    const double rendered = now_ms();
    libcocoa_window_flush_display(wh_macos_window(app->window));
    const double end = now_ms();
    const double elapsed = end - start;
    app->render_ms[step] = rendered - start;
    app->present_ms[step] = end - rendered;
    uisurface_macos_get_stats(app->surface, &after);
    if (after.presentations > before.presentations) ++app->bench_presented;
    if (composing) app->preedit_ms[step - app->bench_total] = elapsed;
    else app->edit_ms[step] = elapsed;

    if (++app->bench_done < app->bench_total * 2) {
        libcocoa_enqueue_main(bench_step, app);
        return;
    }
    report("edit", app->edit_ms, app->bench_total);
    report("preedit", app->preedit_ms, app->bench_total);
    report("part_edit_render", app->render_ms, app->bench_total * 2);
    report("part_present", app->present_ms, app->bench_total * 2);
    const uisurface_metrics metrics = uisurface_get_metrics(app->surface);
    printf("presented=%d/%d surface=%ux%u\n", app->bench_presented, app->bench_total * 2,
           metrics.pixel_width, metrics.pixel_height);
    fflush(stdout);
    shutdown_app(app);
}

/* Sends constructed key events through the window, so that they reach the
 * input view and the current input method, and prints the document state. */
static void type_step(void *context)
{
    static const struct { const char *name, *characters; uint16_t code; } keys[] = {
        {"down", "\xef\x9c\x81", 125}, {"left", "\xef\x9c\x82", 123}, {"k", "k", 40}, {"a", "a", 0},
        {"return", "\r", 36}, {"backspace", "\x7f", 51},
        {"mark", NULL, 0}, {"click", NULL, 0}, {"mark", NULL, 0}, {"cmd-a", NULL, 0},
        {"hold", NULL, 0}, {"find", NULL, 0}, {"tabs", NULL, 0}, {"column", NULL, 0}, {"lines", NULL, 0},
    };
    app_state *app = context;
    if (!app->focused && app->type_wait++ < 200) { /* Activation is asynchronous. */
        libcocoa_run_loop_step(0.02);
        libcocoa_enqueue_main(type_step, app);
        return;
    }
    const int step = app->type_step++;
    if (step == 0) {
        libcocoa_ref source = libcocoa_text_input_copy_source(app->text_client);
        printf("focused=%d input_source=%s\n", app->focused,
               source ? libcocoa_string_utf8(source) : "unknown");
        libcocoa_release(source);
    }
    if (step == (int)(sizeof(keys) / sizeof(keys[0]))) {
        /* What an input method pays to ask for the caret at the end. */
        on_command(app, WH_COMMAND_MOVE_DOCUMENT_END, false);
        const double asked = now_ms();
        const libcocoa_text_range range = libcocoa_text_input_selected_range(app->text_client);
        printf("input_method_query_ms=%.3f utf16_offset=%zu\n", now_ms() - asked, (size_t)range.location);
        fflush(stdout);
        shutdown_app(app);
        return;
    }
    libcocoa_ref window = wh_macos_window(app->window);
    if (keys[step].characters) {
        /* A release must type nothing. */
        for (int down = 1; down >= 0; --down) {
            libcocoa_ref event =
                libcocoa_key_event(window, keys[step].characters, keys[step].code, down, false);
            libcocoa_window_send_event(window, event);
            libcocoa_release(event);
        }
    } else if (!strcmp(keys[step].name, "mark")) {
        /* What an input method does while composing. */
        const libcocoa_text_range end = {4, 0}, none = {LIBCOCOA_TEXT_NOT_FOUND, 0};
        libcocoa_text_input_mark(app->text_client, libcocoa_string_from_utf8("にほんご"), false, end, none);
    } else if (!strcmp(keys[step].name, "click")) {
        for (int down = 1; down >= 0; --down) {
            libcocoa_ref event = libcocoa_mouse_button_event(window, 300, arrange(app).editor.y + 12, down);
            libcocoa_window_send_event(window, event);
            libcocoa_release(event);
        }
    } else if (!strcmp(keys[step].name, "hold")) {
        /* A key held for half a second with the IDE's own repetition. */
        wh_input_set_key_repeat(app->input, 0.2, 0.05);
        for (int down = 1; down >= 0; --down) {
            libcocoa_ref event = libcocoa_key_event(window, "a", 0, down, false);
            libcocoa_window_send_event(window, event);
            libcocoa_release(event);
            for (const double end = now_ms() + 500; now_ms() < end;) libcocoa_run_loop_step(0.01);
        }
        apply_key_repeat(app);
    } else if (!strcmp(keys[step].name, "find")) {
        /* Two letters, Return and Escape in the search field, then a letter
         * that should reach the text again. */
        static const struct { const char *characters; uint16_t code; } typed[] = {
            {"a", 0}, {"a", 0}, {"\r", 36}, {"\x1b", 53}, {"z", 6}};
        find_open(app, false);
        for (size_t i = 0; i < sizeof(typed) / sizeof(typed[0]); ++i) {
            for (int down = 1; down >= 0; --down) {
                libcocoa_ref event = libcocoa_key_event(window, typed[i].characters, typed[i].code, down, false);
                libcocoa_window_send_event(window, event);
                libcocoa_release(event);
            }
            char *query = findbar_copy_query(app->bar);
            const document *now = editor_document(app->tab->ed);
            printf("find %zu: shown=%d query=\"%s\" selection=%zu..%zu length=%zu\n", i,
                   findbar_shown(app->bar), query ? query : "", (size_t)now->selection.anchor,
                   (size_t)now->selection.cursor, doc_length(now));
            free(query);
        }
    } else if (!strcmp(keys[step].name, "tabs")) {
        /* A second tab is typed into, left, and returned to. */
        tab *first = app->tab;
        const size_t length = doc_length(editor_document(first->ed));
        menu_new(app);
        tab *second = app->tab;
        for (int down = 1; down >= 0; --down) {
            libcocoa_ref event = libcocoa_key_event(window, "q", 12, down, false);
            libcocoa_window_send_event(window, event);
            libcocoa_release(event);
        }
        printf("tabs new: count=%zu second=%zu first=%zu\n", tabs_count(app->tabs),
               doc_length(editor_document(second->ed)), doc_length(editor_document(first->ed)));
        menu_next_tab(app);
        printf("tabs next: first=%d length_kept=%d\n", app->tab == first,
               doc_length(editor_document(app->tab->ed)) == length);
        menu_previous_tab(app);
        on_command(app, WH_COMMAND_UNDO, false);
        printf("tabs undo: second=%d modified=%d length=%zu\n", app->tab == second,
               editor_modified(second->ed), doc_length(editor_document(second->ed)));
        menu_new(app);
        tab *third = app->tab;
        activate(app, first);
        close_tab(app, third);
        {
            const uisurface_rect bar = arrange(app).tabs;
            wh_pointer pointer = {.kind = WH_POINTER_DOWN, .x = bar.x + first->x - tabs_offset(app->tabs) + 10,
                                  .y = bar.y + bar.height / 2, .click_count = 1};
            on_pointer(app, &pointer);
            pointer.kind = WH_POINTER_DRAG;
            pointer.x += second->width;
            on_pointer(app, &pointer);
            pointer.kind = WH_POINTER_UP;
            on_pointer(app, &pointer);
            printf("tabs drag: moved=%d first=%d\n", tabs_at(app->tabs, 1) == first, app->tab == first);
        }
        printf("tabs close behind: count=%zu first=%d\n", tabs_count(app->tabs), app->tab == first);
        close_tab(app, second);
        printf("tabs close: count=%zu first=%d\n", tabs_count(app->tabs), app->tab == first);
    } else if (!strcmp(keys[step].name, "column")) {
        /* Three lines are selected downwards with each gesture and typed into. */
        static const char lines[] = "abcd\nefgh\nijkl\n";
        editor_load(app->tab->ed, lines, sizeof(lines) - 1);
        ime_context_notify_text_changed(app->ime);
        relayout(app);
        for (int middle = 1; middle >= 0; --middle) {
            double x, y, height;
            editor_select(app->tab->ed, 1, 1);
            frame(app);
            if (!editor_caret_rect(app->tab->ed, &x, &y, &height)) break;
            static const libcocoa_input_pointer_kind kinds[] = {
                LIBCOCOA_INPUT_POINTER_DOWN, LIBCOCOA_INPUT_POINTER_DRAG, LIBCOCOA_INPUT_POINTER_UP};
            for (int i = 0; i < 3; ++i) {
                libcocoa_ref event = libcocoa_pointer_event(window, x, y + height * (i ? 2.5 : 0.5), kinds[i],
                    middle ? LIBCOCOA_INPUT_BUTTON_MIDDLE : LIBCOCOA_INPUT_BUTTON_PRIMARY,
                    middle ? 0 : LIBCOCOA_MODIFIER_OPTION);
                libcocoa_window_send_event(window, event);
                libcocoa_release(event);
            }
            const bool several = editor_multiple(app->tab->ed);
            on_command(app, middle ? WH_COMMAND_DELETE_FORWARD : WH_COMMAND_TAB, false);
            size_t length;
            char *text = editor_copy_text(app->tab->ed, &length);
            for (size_t i = 0; text && i < length; ++i) if (text[i] == '\n') text[i] = '/';
            printf("column %s: several=%d text=\"%s\"\n", middle ? "middle" : "option", several, text ? text : "");
            free(text);
        }
    } else if (!strcmp(keys[step].name, "lines")) {
        static const char lines[] = "one\ntwo\n";
        editor_load(app->tab->ed, lines, sizeof(lines) - 1);
        ime_context_notify_text_changed(app->ime);
        relayout(app);
        const wh_key down = {.native_code = 125, .modifiers = WH_MOD_ALT, .characters = ""};
        const wh_key copy = {.native_code = 126, .modifiers = WH_MOD_ALT | WH_MOD_SHIFT, .characters = ""};
        editor_select(app->tab->ed, 0, 0);
        const bool moved = on_key(app, &down), copied = on_key(app, &copy);
        menu_comment(app);
        size_t length;
        char *text = editor_copy_text(app->tab->ed, &length);
        for (size_t i = 0; text && i < length; ++i) if (text[i] == '\n') text[i] = '/';
        printf("lines: taken=%d%d text=\"%s\"\n", moved, copied, text ? text : "");
        free(text);
    } else {
        on_command(app, WH_COMMAND_SELECT_ALL, false);
    }
    const document *doc = editor_document(app->tab->ed);
    printf("key=%s cursor=%llu length=%zu composing=%d preedit=\"%s\"\n", keys[step].name,
           (unsigned long long)doc->selection.cursor, doc_length(doc), doc->composing,
           doc->composing ? doc->preedit.bytes : "");
    libcocoa_enqueue_main(type_step, app);
}

/* Selects what --select names, as a click and Shift-clicks would, and draws the
 * whole window into a picture, for checking that a change did not alter it. */
static void window_snapshot(app_state *app)
{
    if (app->snap_select) {
        char *list = app->snap_select, *save = NULL;
        for (char *one = strtok_r(list, ",", &save); one; one = strtok_r(NULL, ",", &save)) {
            const uic_item item = explorer_reveal(app->files, one);
            if (!item) continue;
            if (!app->tree_sel) sel_single(app, one);
            else {
                pathset_add(&app->tree_set, one);
                free(app->tree_sel);
                app->tree_sel = strdup(one);
            }
        }
    }
    if (app->snap_focus) tree_focus_set(app, true);
    app->tree_dirty = true;
    relayout(app);
    const bool written = write_png(app->surface, app->window_snapshot);
    exit(written ? EXIT_SUCCESS : EXIT_FAILURE);
}

void first_frame(void *context)
{
    app_state *app = context;
    if (app->window_snapshot) {
        window_snapshot(app);
        return;
    }
    libcocoa_window_flush_display(wh_macos_window(app->window));
    uisurface_macos_stats stats = {0};
    uisurface_macos_get_stats(app->surface, &stats);
    printf("startup_to_first_frame_ms=%.1f presentations=%llu\n", process_age_ms(),
           (unsigned long long)stats.presentations);
    fflush(stdout);
#ifdef IDE_GAME_PREVIEW
    if (app->preview_test) {
        libcocoa_enqueue_main(preview_check, app);
        return;
    }
#endif
    if (app->type_test) {
        libcocoa_enqueue_main(type_step, app);
        return;
    }
    if (!app->bench_total) return;
    /* Edit in the middle of the document. */
    for (int i = 0; i < 4; ++i) editor_command(app->tab->ed, WH_COMMAND_MOVE_DOWN, false);
    editor_command(app->tab->ed, WH_COMMAND_MOVE_LINE_END, false);
    frame(app);
    libcocoa_enqueue_main(bench_step, app);
}

bool write_png(uisurface *surface, const char *path)
{
    uisurface_image image;
    if (!uisurface_get_image(surface, &image)) return false;
    const uisurface_metrics metrics = uisurface_get_metrics(surface);
    CGColorSpaceRef colors = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef context = CGBitmapContextCreate((void *)image.rgba, metrics.pixel_width, metrics.pixel_height,
        8, image.stride, colors, (uint32_t)kCGImageAlphaPremultipliedLast);
    CGImageRef picture = context ? CGBitmapContextCreateImage(context) : NULL;
    CFURLRef url = CFURLCreateFromFileSystemRepresentation(NULL, (const UInt8 *)path, (CFIndex)strlen(path), false);
    CGImageDestinationRef destination = url ?
        CGImageDestinationCreateWithURL(url, CFSTR("public.png"), 1, NULL) : NULL;
    bool written = false;
    if (destination && picture) {
        CGImageDestinationAddImage(destination, picture, NULL);
        written = CGImageDestinationFinalize(destination);
    }
    if (destination) CFRelease(destination);
    if (url) CFRelease(url);
    CGImageRelease(picture);
    CGContextRelease(context);
    CGColorSpaceRelease(colors);
    return written;
}

/* Renders the initial editor without a window. */
int snapshot(app_state *app, const char *path)
{
    app->surface = uisurface_create();
    if (!app->surface || uisurface_resize(app->surface, 560, 220, 2) != UISURFACE_OK) return EXIT_FAILURE;
    editor_set_focused(app->tab->ed, true);
    choose_highlight(app);
    editor_render(app->tab->ed, app->surface);
    const bool written = write_png(app->surface, path);
    uisurface_destroy(app->surface);
    tabs_destroy(app->tabs);
    return written ? EXIT_SUCCESS : EXIT_FAILURE;
}

/* The sample followed by filler lines, for measuring larger documents. */
char *initial_text(int lines)
{
    static const char filler[] = "let value = 0 // 計測用の行です。\n";
    const size_t base = sizeof(sample) - 1, size = sizeof(filler) - 1;
    char *text = malloc(base + (size_t)lines * size + 1);
    if (!text) return NULL;
    memcpy(text, sample, base);
    for (int i = 0; i < lines; ++i) memcpy(text + base + (size_t)i * size, filler, size);
    text[base + (size_t)lines * size] = '\0';
    return text;
}
