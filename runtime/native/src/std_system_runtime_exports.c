#include "../include/reml_runtime.h"

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/*
 * Native export bridge for the std.system.runtime and std.system.inspect facades.
 * The source rename phase aligns file names and paths with the std_* convention
 * while retaining the Runtime_* compatibility symbols.
 */

REML_WEAK void* Runtime_u002Eruntime_capabilities(void) { return NULL; }

REML_WEAK void* Runtime_u002Ehas_capability(reml_string_t capability) {
    return reml_println_str(capability);
}

REML_WEAK void* Runtime_u002Eregister_bridge(reml_string_t bridge_id) {
    return reml_println_str(bridge_id);
}

REML_WEAK void* Runtime_u002Eacquire_bridge(reml_string_t bridge_id) {
    return reml_println_str(bridge_id);
}
