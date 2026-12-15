#include "app_state.h"
#include "app_services.h"

/* Keeping the file list in step with the tree and the disk. */

/* Watches the folders the file list has open. */
void watch_tree(app_state *app)
{
    size_t count;
    char **folders = explorer_open_folders(app->files, &count);
    watcher_set_folders(app->watch, folders, count);
    for (size_t i = 0; i < count; ++i) free(folders[i]);
    free(folders);
}

void select_in_tree(app_state *app)
{
    app->tree_current = app->tab->file.path ? explorer_find(app->files, app->tab->file.path) : UIC_ITEM_NONE;
    app->tree_dirty = true;
    app->tree_measured = false; /* The rows may have changed. */
}

void refresh_tree(app_state *app)
{
    explorer_refresh(app->files);
    select_in_tree(app);
    watch_tree(app);
    frame(app);
}

/* Updates the file list for the document now open. */
void show_in_tree(app_state *app)
{
    if (app->tab->file.path) {
        if (!explorer_root(app->files)) {
            char folder[PATH_MAX];
            snprintf(folder, sizeof(folder), "%.*s", (int)(file_name(&app->tab->file) - app->tab->file.path),
                     app->tab->file.path);
            if (explorer_set_root(app->files, folder)) app->tree_shown = true;
        }
        app->tree_current = explorer_reveal(app->files, app->tab->file.path);
    } else {
        app->tree_current = UIC_ITEM_NONE;
    }
    app->tree_dirty = true;
    app->tree_measured = false;
    watch_tree(app);
}

void menu_toggle_tree(void *context)
{
    app_state *app = context;
    app->tree_shown = !app->tree_shown;
    if (!app->tree_shown) tree_focus_set(app, false);
    relayout(app);
}

void menu_refresh_tree(void *context)
{
    refresh_tree(context);
}
