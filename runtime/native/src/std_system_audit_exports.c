#include "../include/reml_runtime.h"
#include <stdio.h>
#include <string.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/*
 * Native export bridge for the std.system.audit facade.
 * The source rename phase aligns file names and paths with the std_* convention
 * while retaining the Audit_* compatibility symbols.
 */

REML_WEAK void* Audit_u002Eemit(reml_string_t message) {
    char event_buffer[512];
    char line_buffer[1024];
    reml_string_t line;

    event_buffer[0] = '\0';
    if (message.data != NULL && message.length > 0 && (size_t)message.length < sizeof(event_buffer)) {
        memcpy(event_buffer, message.data, (size_t)message.length);
        event_buffer[message.length] = '\0';
    }

    snprintf(
        line_buffer,
        sizeof(line_buffer),
        "audit.emit event=%s category=std.system.audit",
        event_buffer
    );
    line.data = line_buffer;
    line.length = (int64_t)strlen(line_buffer);
    return reml_println_str(line);
}
