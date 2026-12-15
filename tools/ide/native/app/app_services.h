#ifndef IDE_APP_SERVICES_H
#define IDE_APP_SERVICES_H

#include "app_state.h"
#include "tree_model.h"

/* What the parts of the application call in each other. The ones whose bodies
 * are in main.c stay there until their own part is moved out. */

#ifdef IDE_GAME_PREVIEW
void preview_open(app_state *app);
void preview_close(app_state *app);
void preview_focus(app_state *app, bool active);
void preview_paint(app_state *app, uisurface_rect area);
bool preview_key(app_state *app, const wh_key *key);
void preview_check(void *context);
#endif
void install_menus(app_state *app);
void context_menu(app_state *app, layout at, const wh_pointer *pointer);

bool on_command(void *context, wh_command command, bool extend);
bool tabs_busy(const app_state *app);
void sel_single(app_state *app, const char *path);
void close_tab(app_state *app, tab *which);
bool activate(app_state *app, tab *which);
void reveal_in_finder(const char *path);
void menu_use_selection(void *context);
void menu_settings(void *context);
void menu_search_folder(void *context);
void menu_save_as(void *context);
void menu_save(void *context);
void menu_replace(void *context);
void menu_reload(void *context);
void menu_open_folder(void *context);
void menu_open_file(void *context);
void menu_open(void *context);
void menu_new(void *context);
void menu_go_to_line(void *context);
void menu_find_previous(void *context);
void menu_find_next(void *context);
void menu_find(void *context);
void menu_definition(void *context);
void menu_close_tab(void *context);
bool inside(uisurface_rect area, double x, double y);
void frame(app_state *app);
void end_composition(app_state *app);
void dismiss(app_state *app);
void copy_text(const char *text);
void click_tree(app_state *app, double y);
bool can_reload(void *context);
bool can_ask(void *context);

void tree_focus_set(app_state *app, bool focus);
bool tree_key(app_state *app, const wh_key *key);













bool analysing(void *context);
bool can_comment(void *context);
bool can_go_back(void *context);
bool can_tree_paste(void *context);
void menu_add_occurrence(void *context);
void menu_back(void *context);
void menu_comment(void *context);
void menu_copy_down(void *context);
void menu_copy_up(void *context);
void menu_focus_tree(void *context);
void menu_format(void *context);
void menu_indent(void *context);
void menu_move_down(void *context);
void menu_move_up(void *context);
void menu_next_problem(void *context);
void menu_outdent(void *context);
void menu_refresh_tree(void *context);
void menu_suggest(void *context);
void menu_toggle_line_numbers(void *context);
void menu_toggle_panel(void *context);
void menu_toggle_tree(void *context);
void menu_tree_copy(void *context);
void menu_tree_copy_path(void *context);
void menu_tree_copy_relative(void *context);
void menu_tree_cut(void *context);
void menu_tree_delete(void *context);
void menu_tree_duplicate(void *context);
void menu_tree_new_file(void *context);
void menu_tree_new_folder(void *context);
void menu_tree_rename(void *context);
void menu_tree_reveal(void *context);
void menu_tree_search(void *context);
void menu_zoom_in(void *context);

bool can_stop(void *context);
bool can_tree_item(void *context);
void menu_check(void *context);
void menu_next_tab(void *context);
void menu_previous_tab(void *context);
void menu_run(void *context);
void menu_stop(void *context);
void menu_zoom_out(void *context);
void menu_zoom_reset(void *context);

void drag_tree_item(app_state *app, const wh_pointer *pointer, layout at);
void press_tree_row(app_state *app, double y, unsigned modifiers);

long ask(app_state *app, const char *title, const char *detail, const char *const *buttons, size_t count);
void box_open_name(app_state *app, int op, const char *folder, const char *from, const char *initial);
void hold_caret(app_state *app, bool restart);
void open_path(app_state *app, const char *path);

/* Vim key handling. */
bool keys_enabled(const app_state *app);
bool keys_handle(app_state *app, const wh_key *key);
/* Called after the settings or the active document changed. */
void keys_settings_changed(app_state *app);
void keys_document_changed(app_state *app);
void keys_prepare_editor(app_state *app, editor *ed);
void keys_focus(app_state *app, bool focused);
/* The line of the status area: the mode, pending keys and the command line. */
size_t keys_status(app_state *app, char *out, size_t capacity);
void relayout(app_state *app);
void say(app_state *app, const char *what);
void select_in_tree(app_state *app);
void show_document(app_state *app);
void watch_tree(app_state *app);

void box_open_in(app_state *app, int mode, const char *root);




















void name_commit(app_state *app, int op, const char *folder, const char *from, const char *name);



const char *name_problem(const app_state *app, const char *name);



void tree_clip(app_state *app, bool cut);



void tree_select_all(app_state *app);



void box_accept(void *context, ptrdiff_t row);
void box_changed(void *context);
void box_close(void *context);
void box_moved(void *context);
void paint_box(app_state *app, palette_rect area);

void edited(app_state *app);
double now_ms(void);
char *selected_phrase(app_state *app);

void find_changed(void *context);
void find_close(void *context);
void find_open(app_state *app, bool replacing);
void find_replace(void *context);
void find_replace_all(void *context);
void find_step(void *context, bool backward);
void paint_find(app_state *app, uisurface_rect area);

void accept_suggestion(app_state *app);
bool analysable(const app_state *app);
void analyse_document(app_state *app);
void format_document(app_state *app);
void show_type_info(app_state *app);
void go_to_definition(app_state *app);
void paint_popup(app_state *app);
uisurface_rect popup_area(app_state *app, uisurface_rect within);
void start_analysis(app_state *app);
void stop_analysis(app_state *app);
void suggest(app_state *app);

void check_saved(app_state *app);
bool is_reml(const app_state *app);

void schedule_analysis(app_state *app);



bool may_quit(app_state *app);
libcocoa_termination_decision may_terminate(void *context);
tab *new_tab(app_state *app);
void perform(app_state *app, next_action action);
void start_job(app_state *app, bool check);

void document_changed(app_state *app);
void ime_edited(void *context);
void keep_now(app_state *app, bool quitting);
void schedule_disk(app_state *app);
bool settle_all(app_state *app);
void show_dialog(app_state *app, filedialogbridge_kind kind, next_action after);
void show_in_tree(app_state *app);
void style_editor(app_state *app, editor *ed);









void first_frame(void *context);
char *initial_text(int lines);
int snapshot(app_state *app, const char *path);

void apply_key_repeat(app_state *app);
/* The reml and language server commands: an environment variable first, then the
 * setting when it names a file, then the default built in. apply_tools also gives
 * the frontend to what reml starts, unless the environment already did. */
const char *tool_reml(const app_state *app);
const char *tool_server(const app_state *app);
void apply_tools(const app_state *app);
layout arrange(const app_state *app);
void choose_highlight(app_state *app);
bool on_key(void *context, const wh_key *key);
void on_pointer(void *context, const wh_pointer *pointer);
void shutdown_app(void *context);
bool write_png(uisurface *surface, const char *path);





uisurface_rect panel_grip(const app_state *app, layout at);
double panel_height_for(const app_state *app, double wanted);
uisurface_rect tree_grip(const app_state *app, layout at);
double tree_width_for(const app_state *app, double wanted);

void blink(void *context);





ime_result input_apply(void *context, const ime_transaction *transaction, uint64_t *revision);
ime_result input_document(void *context, ime_document_info *out);
ime_result input_hit(void *context, ime_point point, uint64_t *out);
ime_result input_rect(void *context, ime_range range, ime_range *actual, ime_rect *out);
ime_result input_text(void *context, uint64_t revision, ime_range range, char *out);
void on_focus(void *context, bool focused);
void on_scroll(void *context, const wh_scroll *scroll);
void redraw(void *context, uisurface *surface, uisurface_result result);

void change_lines(app_state *app, editor_line_action action);
bool copy_selection(editor *from);

void appearance_changed(void *context, bool dark);
void apply_appearance(app_state *app);
void disk_events(void *context);
void restyle(app_state *app, bool dark);

























void refresh_tree(app_state *app);

#endif
