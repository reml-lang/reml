#include <filedialogbridge/macos.h>
#include <libcocoa/panels.h>

#include "request.h"
#include <stdlib.h>
#include <string.h>

typedef struct {
    filedialogbridge_request handle;
    size_t references;
    libcocoa_ref parent;
    libcocoa_ref panel;
    libcocoa_ref close_observer;
    libcocoa_ref title;
    libcocoa_ref directory;
    libcocoa_ref filename;
    libcocoa_ref types;
    bool folder;
    bool open;
    bool multiple;
    filedialogbridge_status status;
    filedialogbridge_error error;
    libcocoa_ref urls;
} mac_request;

static char parent_request_key;

static void *retain_request(mac_request *request)
{
    ++request->references;
    return request;
}

static void release_request(void *context)
{
    mac_request *request = context;
    if (--request->references == 0) {
        libcocoa_release(request->parent);
        libcocoa_release(request->title);
        libcocoa_release(request->directory);
        libcocoa_release(request->filename);
        libcocoa_release(request->types);
        free(request);
    }
}

static bool prepare_options(mac_request *request, const filedialogbridge_options *options)
{
    request->open = options->kind != FILEDIALOGBRIDGE_SAVE;
    request->folder = options->kind == FILEDIALOGBRIDGE_OPEN_FOLDER;
    request->multiple = options->allow_multiple != 0;
    if (options->title) {
        request->title = libcocoa_retain(libcocoa_string_from_utf8(options->title));
        if (!request->title) {
            return false;
        }
    }
    if (options->initial_directory) {
        libcocoa_ref path = libcocoa_string_from_utf8(options->initial_directory);
        if (!path || options->initial_directory[0] != '/') {
            return false;
        }
        request->directory = libcocoa_directory_url(path);
        if (!request->directory) {
            return false;
        }
    }
    if (options->default_filename) {
        const char *name = options->default_filename;
        if (!*name || strchr(name, '/') || strcmp(name, ".") == 0 || strcmp(name, "..") == 0) {
            return false;
        }
        request->filename = libcocoa_retain(libcocoa_string_from_utf8(name));
        if (!request->filename) {
            return false;
        }
    }
    request->types = libcocoa_file_types(options->extensions, options->extension_count);
    return request->types != NULL;
}

static filedialogbridge_error copy_paths(libcocoa_ref urls, const char **paths, size_t *copied)
{
    const size_t count = libcocoa_array_count(urls);
    for (size_t i = 0; i < count; ++i) {
        const char *path = libcocoa_url_native_path(libcocoa_array_at(urls, i));
        if (!path || path[0] != '/' || !libcocoa_string_from_utf8(path)) {
            return FILEDIALOGBRIDGE_INVALID_RESULT;
        }
        const size_t length = strlen(path) + 1;
        char *copy = malloc(length);
        if (!copy) {
            return FILEDIALOGBRIDGE_OUT_OF_MEMORY;
        }
        memcpy(copy, path, length);
        paths[(*copied)++] = copy;
    }
    return FILEDIALOGBRIDGE_OK;
}

static void notify_result(void *context)
{
    mac_request *request = context;
    libcocoa_ref pool = libcocoa_pool_create();
    if (request->handle.callback) {
        filedialogbridge_result result = {.status = request->status, .error = request->error};
        const char **paths = NULL;
        size_t copied = 0;
        if (request->status == FILEDIALOGBRIDGE_SELECTED) {
            paths = calloc(libcocoa_array_count(request->urls), sizeof(*paths));
            result.error = paths ? copy_paths(request->urls, paths, &copied) :
                                    FILEDIALOGBRIDGE_OUT_OF_MEMORY;
            if (result.error == FILEDIALOGBRIDGE_OK) {
                result.paths = paths;
                result.path_count = copied;
            } else {
                result.status = FILEDIALOGBRIDGE_FAILED;
            }
        }
        fdb_request_notify(&request->handle, &result);
        for (size_t i = 0; i < copied; ++i) {
            free((void *)paths[i]);
        }
        free(paths);
    }
    libcocoa_release(request->urls);
    request->urls = NULL;
    libcocoa_pool_drain(pool);
    release_request(request);
}

static void finish(mac_request *request, filedialogbridge_status status,
                   filedialogbridge_error error, libcocoa_ref urls, bool close_panel)
{
    if (!fdb_request_commit(&request->handle)) {
        return;
    }
    libcocoa_ref parent = libcocoa_weak_lock(request->parent);
    libcocoa_window_remove_observer(request->close_observer);
    request->close_observer = NULL;
    libcocoa_ref panel = request->panel;
    request->panel = NULL;
    if (close_panel) {
        libcocoa_file_panel_cancel(panel);
    }
    libcocoa_release(panel);
    if (parent && libcocoa_associated_context(parent, &parent_request_key) == request) {
        libcocoa_set_associated_context(parent, &parent_request_key, NULL);
    }
    libcocoa_release(parent);
    if (request->handle.callback) {
        request->status = status;
        request->error = error;
        request->urls = libcocoa_retain(urls);
        libcocoa_enqueue_main(notify_result, retain_request(request));
    }
}

static void cancel_request(void *context)
{
    finish(context, FILEDIALOGBRIDGE_CANCELLED, FILEDIALOGBRIDGE_OK, NULL, true);
}

static void panel_response(void *context, long response)
{
    mac_request *request = context;
    if (!request->handle.pending) {
        return;
    }
    if (response == LIBCOCOA_PANEL_CANCEL) {
        finish(request, FILEDIALOGBRIDGE_CANCELLED, FILEDIALOGBRIDGE_OK, NULL, false);
        return;
    }
    if (response != LIBCOCOA_PANEL_ACCEPT) {
        finish(request, FILEDIALOGBRIDGE_FAILED, FILEDIALOGBRIDGE_PLATFORM_ERROR, NULL, false);
        return;
    }
    libcocoa_ref urls = libcocoa_file_panel_urls(request->panel, request->open);
    size_t count = libcocoa_array_count(urls);
    if (count == 0 || (!request->multiple && count != 1)) {
        finish(request, FILEDIALOGBRIDGE_FAILED, FILEDIALOGBRIDGE_INVALID_RESULT, NULL, false);
    } else {
        finish(request, FILEDIALOGBRIDGE_SELECTED, FILEDIALOGBRIDGE_OK, urls, false);
    }
    libcocoa_release(urls);
}

static void show_panel(mac_request *request, libcocoa_ref parent)
{
    if (!libcocoa_window_is_visible_parent(parent)) {
        cancel_request(request);
        return;
    }
    if (libcocoa_window_has_sheet(parent)) {
        finish(request, FILEDIALOGBRIDGE_FAILED, FILEDIALOGBRIDGE_PARENT_BUSY, NULL, false);
        return;
    }
    libcocoa_ref panel = libcocoa_file_panel(request->open, request->multiple);
    if (!panel) {
        finish(request, FILEDIALOGBRIDGE_FAILED, FILEDIALOGBRIDGE_PLATFORM_ERROR, NULL, false);
        return;
    }
    libcocoa_file_panel_configure(panel, request->title, request->directory,
                                   request->filename, request->types);
    if (request->folder) libcocoa_file_panel_choose_directories(panel);
    request->panel = panel;
    if (!libcocoa_file_panel_begin(panel, parent, panel_response, release_request,
                                    retain_request(request))) {
        release_request(request);
        finish(request, FILEDIALOGBRIDGE_FAILED, FILEDIALOGBRIDGE_OUT_OF_MEMORY, NULL, true);
    }
}

static void show_queued(void *context)
{
    mac_request *request = context;
    if (request->handle.pending) {
        libcocoa_ref pool = libcocoa_pool_create();
        libcocoa_ref parent = libcocoa_weak_lock(request->parent);
        show_panel(request, parent);
        libcocoa_release(parent);
        libcocoa_pool_drain(pool);
    }
    release_request(request);
}

filedialogbridge_error filedialogbridge_macos_start(void *parent,
                                                    const filedialogbridge_options *options,
                                                    filedialogbridge_callback callback,
                                                    void *userdata,
                                                    filedialogbridge_request **out_request)
{
    if (out_request) {
        *out_request = NULL;
    }
    if (!libcocoa_is_main_thread()) {
        return FILEDIALOGBRIDGE_WRONG_THREAD;
    }
    if (!options || !callback || !out_request) {
        return FILEDIALOGBRIDGE_INVALID_ARGUMENT;
    }
    if (!libcocoa_window_is_visible_parent(parent)) {
        return FILEDIALOGBRIDGE_INVALID_PARENT;
    }
    if (libcocoa_associated_context(parent, &parent_request_key) || libcocoa_window_has_sheet(parent)) {
        return FILEDIALOGBRIDGE_PARENT_BUSY;
    }
    if (!fdb_options_valid_shape(options)) {
        return FILEDIALOGBRIDGE_INVALID_ARGUMENT;
    }

    mac_request *request = calloc(1, sizeof(*request));
    if (!request) {
        return FILEDIALOGBRIDGE_OUT_OF_MEMORY;
    }
    request->references = 1;
    libcocoa_ref pool = libcocoa_pool_create();
    bool valid = prepare_options(request, options);
    libcocoa_pool_drain(pool);
    if (!valid) {
        release_request(request);
        return FILEDIALOGBRIDGE_INVALID_ARGUMENT;
    }
    request->parent = libcocoa_weak_create(parent);
    request->close_observer = libcocoa_window_observe_close(parent, cancel_request, request);
    if (!request->parent || !request->close_observer) {
        libcocoa_window_remove_observer(request->close_observer);
        release_request(request);
        return FILEDIALOGBRIDGE_OUT_OF_MEMORY;
    }
    request->handle = (filedialogbridge_request){
        .platform = request, .callback = callback, .userdata = userdata, .pending = true
    };
    libcocoa_set_associated_context(parent, &parent_request_key, request);
    *out_request = &request->handle;
    libcocoa_enqueue_main(show_queued, retain_request(request));
    return FILEDIALOGBRIDGE_OK;
}

filedialogbridge_error filedialogbridge_cancel(filedialogbridge_request *request)
{
    if (!libcocoa_is_main_thread()) {
        return FILEDIALOGBRIDGE_WRONG_THREAD;
    }
    if (request) {
        cancel_request(request->platform);
    }
    return FILEDIALOGBRIDGE_OK;
}

filedialogbridge_error filedialogbridge_destroy(filedialogbridge_request *request)
{
    if (!libcocoa_is_main_thread()) {
        return FILEDIALOGBRIDGE_WRONG_THREAD;
    }
    if (request) {
        mac_request *platform = request->platform;
        request->platform = NULL;
        fdb_request_suppress(request);
        cancel_request(platform);
        release_request(platform);
    }
    return FILEDIALOGBRIDGE_OK;
}
