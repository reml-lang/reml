#include "tree_model.h"

#include "fileops.h"

#ifdef _WIN32
#include "platform_win32.h" /* PATH_MAX */
#else
#include <limits.h>
#endif
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

char *join_path(const char *folder, const char *name)
{
    const size_t size = strlen(folder) + strlen(name) + 2;
    char *path = malloc(size);
    const size_t end = strlen(folder);
    if (path) snprintf(path, size, "%s%s%s", folder, end && folder[end - 1] == '/' ? "" : "/", name);
    return path;
}

const char *base_name(const char *path)
{
    const char *slash = strrchr(path, '/');
    return slash ? slash + 1 : path;
}

void tree_roots(const pathset *selected, const char *focus, pathset *roots)
{
    pathset chosen = {0};
    for (size_t i = 0; i < selected->count; ++i) {
        if (fileops_exists(selected->items[i])) pathset_add(&chosen, selected->items[i]);
    }
    if (!chosen.count && focus && fileops_exists(focus)) pathset_add(&chosen, focus);
    pathset_roots(&chosen, roots);
    pathset_clear(&chosen);
}

bool tree_may_move_into(const char *from, const char *folder)
{
    char parent[PATH_MAX];
    fileops_parent(from, parent, sizeof(parent));
    if (!strcmp(parent, folder)) return false;
    if (fileops_is_folder(from) && fileops_inside(folder, from)) return false;
    char *to = join_path(folder, base_name(from));
    const bool taken = !to || fileops_exists(to);
    free(to);
    return !taken;
}

void tree_delete_text(const pathset *roots, char *title, size_t title_size, char *detail, size_t detail_size)
{
    snprintf(title, title_size, "%s", roots->count == 1 ? "ゴミ箱に入れますか？" : "選んだ項目をゴミ箱に入れますか？");
    if (roots->count == 1) {
        snprintf(detail, detail_size, "%s\n%s", roots->items[0],
                 fileops_is_folder(roots->items[0]) ? "フォルダは中身ごとゴミ箱に入れます。ゴミ箱から戻せます。"
                                                    : "ゴミ箱から戻せます。");
        return;
    }
    size_t used = (size_t)snprintf(detail, detail_size, "%zu 個の項目:\n", roots->count);
    for (size_t i = 0; i < roots->count && i < 8 && used + 64 < detail_size; ++i) {
        used += (size_t)snprintf(detail + used, detail_size - used, "%s\n", base_name(roots->items[i]));
    }
    if (roots->count > 8 && used < detail_size) used += (size_t)snprintf(detail + used, detail_size - used, "…\n");
    if (used < detail_size) snprintf(detail + used, detail_size - used, "フォルダは中身ごと入れます。ゴミ箱から戻せます。");
}

tree_action tree_key_action(unsigned code, bool shift, bool other, bool command, const tree_cursor *at)
{
    if (other) {
        /* Command + Delete puts the selection in the Trash, as in the Finder. */
        return command && code == TREE_KEY_BACKSPACE ? (tree_action){TREE_DELETE, 0, false}
                                                               : (tree_action){TREE_PASS, 0, false};
    }
    const long page = at->page > 1 ? at->page : 1;
    switch (code) {
    case TREE_KEY_UP: return (tree_action){TREE_GO, at->here < 0 ? 0 : at->here - 1, shift};
    case TREE_KEY_DOWN: return (tree_action){TREE_GO, at->here + 1, shift};
    case TREE_KEY_HOME: return (tree_action){TREE_GO, 0, shift};
    case TREE_KEY_END: return (tree_action){TREE_GO, at->count - 1, shift};
    case TREE_KEY_PAGE_UP: return (tree_action){TREE_GO, at->here - page, shift};
    case TREE_KEY_PAGE_DOWN: return (tree_action){TREE_GO, at->here + page, shift};
    case TREE_KEY_LEFT:
        if (!at->has_item) break;
        if (at->is_folder && at->is_open) return (tree_action){TREE_TOGGLE, 0, false};
        if (at->parent_row >= 0) return (tree_action){TREE_GO, at->parent_row, false};
        break;
    case TREE_KEY_RIGHT:
        if (!at->has_item || !at->is_folder) break;
        if (!at->is_open) return (tree_action){TREE_TOGGLE, 0, false};
        if (at->has_child) return (tree_action){TREE_GO, at->here + 1, false};
        break;
    case TREE_KEY_SPACE:
        if (!at->has_item) break;
        return (tree_action){at->is_folder ? TREE_TOGGLE : TREE_OPEN_FILE, 0, false};
    case TREE_KEY_RETURN:
    case TREE_KEY_ENTER: return (tree_action){TREE_RENAME, 0, false};
    case TREE_KEY_FORWARD_DELETE: return (tree_action){TREE_DELETE, 0, false};
    case TREE_KEY_ESCAPE: return (tree_action){at->selected > 1 ? TREE_UNSELECT : TREE_LEAVE, 0, false};
    case TREE_KEY_TAB: return (tree_action){TREE_LEAVE, 0, false};
    default: break;
    }
    return (tree_action){TREE_SWALLOW, 0, false};
}
