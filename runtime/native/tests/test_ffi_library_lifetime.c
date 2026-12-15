#include "reml_runtime.h"
#include "reml_os.h"

#ifdef NDEBUG
#undef NDEBUG
#endif
#include <assert.h>
#include <stdio.h>
#include <string.h>

#ifdef REML_PLATFORM_WINDOWS
#include "reml_windows_compat.h"
#else
#include <dlfcn.h>
#endif

/* 型付き入口のC提供元を直接呼び、ローダー参照を観測する。 */
void *reml_std_interop_ffi_load_v1(void *path, void *options);
void *reml_std_interop_ffi_close_v1(void *library);
void *reml_std_interop_ffi_symbol_v1(void *library, void *name, void *layouts);
void *reml_std_interop_ffi_call_v1(void *function, void *arguments);

static void *external_handle;
static atomic_uint loader_releases;

#ifdef REML_PLATFORM_WINDOWS
static const char fixture_path[] = u8".\\reml_ffi_\u5bff\u547d.dll";
static const wchar_t fixture_wide_path[] = L".\\reml_ffi_\u5bff\u547d.dll";

void reml_test_library_close(HMODULE handle) {
    assert(handle == external_handle);
    atomic_fetch_add(&loader_releases, 1);
    assert(FreeLibrary(handle));
}
#else
int reml_test_dlclose(void *handle) {
    assert(handle == external_handle);
    atomic_fetch_add(&loader_releases, 1);
    const int result = dlclose(handle);
    assert(result == 0);
    return result;
}
#endif

static pthread_mutex_t call_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t call_condition = PTHREAD_COND_INITIALIZER;
static bool entered;
static bool may_return;

static void pause_in_library(void) {
    assert(pthread_mutex_lock(&call_mutex) == 0);
    entered = true;
    assert(pthread_cond_signal(&call_condition) == 0);
    while (!may_return) {
        assert(pthread_cond_wait(&call_condition, &call_mutex) == 0);
    }
    assert(pthread_mutex_unlock(&call_mutex) == 0);
}

static bool image_loaded(const char *path) {
#ifdef REML_PLATFORM_WINDOWS
    (void)path;
    return GetModuleHandleW(L"reml_ffi_\u5bff\u547d.dll") != NULL;
#else
    void *probe = dlopen(path, RTLD_NOW | RTLD_LOCAL | RTLD_NOLOAD);
    if (probe == NULL) {
        return false;
    }
    assert(dlclose(probe) == 0);
    return true;
#endif
}

static void *box_text(const char *text) {
    return reml_box_string((reml_string_t){text, (int64_t)strlen(text)});
}

static void *load_library(const char *path) {
    void *boxed_path = box_text(path);
    void *options = reml_adt_new(0, NULL);
    void *loaded = reml_std_interop_ffi_load_v1(boxed_path, options);
    dec_ref(options);
    dec_ref(boxed_path);
    assert(reml_is_ctor_Ok(loaded));
    return loaded;
}

static void *find_symbol(void *library, const char *name, void *layouts) {
    void *boxed_name = box_text(name);
    void *result = reml_std_interop_ffi_symbol_v1(library, boxed_name, layouts);
    dec_ref(boxed_name);
    return result;
}

static void assert_library_closed(void *result) {
    assert(reml_is_ctor_Err(result));
    void *error = reml_ctor_payload_Err(result);
    reml_string_t code = reml_unbox_string(reml_field_access(error, "1"));
    const char expected[] = "ffi.library.closed";
    assert(code.data != NULL && code.length == (int64_t)(sizeof(expected) - 1));
    assert(memcmp(code.data, expected, sizeof(expected) - 1) == 0);
    dec_ref(result);
}

static void *call_function(void *function) {
    void *argument = reml_box_float(5.0);
    void *result = reml_std_interop_ffi_call_v1(function, argument);
    dec_ref(argument);
    return result;
}

typedef struct {
    void *function;
    void *result;
} worker_call_t;

static void call_on_worker(void *context) {
    worker_call_t *call = context;
    call->result = call_function(call->function);
}

static void assert_call_result(void *result) {
    assert(reml_is_ctor_Ok(result));
    assert(reml_unbox_float(reml_ctor_payload_Ok(result)) == 32.0);
    dec_ref(result);
}

int main(int argc, char **argv) {
#ifdef REML_PLATFORM_WINDOWS
    (void)argv;
    assert(argc == 1);
    const char *path = fixture_path;
    assert(!image_loaded(path));
    external_handle = LoadLibraryW(fixture_wide_path);
    assert(external_handle != NULL);
    FARPROC hook_address = GetProcAddress(external_handle, "reml_ffi_test_set_on_call");
#else
    assert(argc == 2);
    const char *path = argv[1];
    assert(!image_loaded(path));
    external_handle = dlopen(path, RTLD_NOW | RTLD_LOCAL);
    assert(external_handle != NULL);
    void *hook_address = dlsym(external_handle, "reml_ffi_test_set_on_call");
#endif
    assert(hook_address != NULL);
    void (*set_hook)(void (*)(void)) = NULL;
    memcpy(&set_hook, &hook_address, sizeof(set_hook));
    set_hook(pause_in_library);

    void *loaded = load_library(path);
    void *library = reml_ctor_payload_Ok(loaded);
    void *layouts = reml_raw_layout_bundle_new_v2(2);
    assert(layouts != NULL);
    for (size_t index = 0; index < 2; ++index) {
        assert(reml_raw_layout_bundle_set_v2(
            layouts, index, sizeof(double), _Alignof(double), true, REML_RAW_CARRIER_F64_V2
        ));
    }
    void *sentinel = find_symbol(library, "reml_ffi_test_sentinel", layouts);
    void *blocking = find_symbol(library, "reml_ffi_test_call_with_hook", layouts);
    assert(reml_is_ctor_Ok(sentinel) && reml_is_ctor_Ok(blocking));
    reml_os_thread_t worker = {0};
    worker_call_t call = {reml_ctor_payload_Ok(blocking), NULL};
    assert(reml_os_thread_start(&worker, call_on_worker, &call) == REML_OS_SUCCESS);
    assert(pthread_mutex_lock(&call_mutex) == 0);
    while (!entered) {
        assert(pthread_cond_wait(&call_condition, &call_mutex) == 0);
    }
    assert(pthread_mutex_unlock(&call_mutex) == 0);

    inc_ref(library);
    void *closed = reml_std_interop_ffi_close_v1(library);
    assert(reml_is_ctor_Ok(closed));
    dec_ref(closed);
    assert_library_closed(find_symbol(library, "reml_ffi_test_sentinel", layouts));
    dec_ref(layouts);
    dec_ref(loaded);
    assert_call_result(call_function(reml_ctor_payload_Ok(sentinel)));
    dec_ref(sentinel);
    dec_ref(blocking);
    assert(atomic_load(&loader_releases) == 0);
    puts("論理close後も取得済み関数を実行でき、実行中の最後の参照でローダー解放を保留");

    assert(pthread_mutex_lock(&call_mutex) == 0);
    may_return = true;
    assert(pthread_cond_signal(&call_condition) == 0);
    assert(pthread_mutex_unlock(&call_mutex) == 0);
    assert(reml_os_thread_join(&worker) == REML_OS_SUCCESS);
    assert_call_result(call.result);
    assert(atomic_load(&loader_releases) == 1);
    assert(image_loaded(path));
    puts("呼び出し終了時にRemlのローダー参照を一度だけ解放し、外部参照でロードを維持");

    set_hook(NULL);
#ifdef REML_PLATFORM_WINDOWS
    assert(FreeLibrary(external_handle));
    assert(!image_loaded(path));
#else
    assert(dlclose(external_handle) == 0);
#endif
    puts(image_loaded(path) ? "外部参照の解放後もイメージがロード済み"
                            : "外部参照の解放後にイメージのアンロードを観測");
    assert(atomic_load(&loader_releases) == 1);
    return 0;
}
