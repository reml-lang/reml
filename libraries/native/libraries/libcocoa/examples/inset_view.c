#include <libcocoa/interface.h>
#include <libcocoa/table_view.h>
#include <libcocoa/views.h>
#include <libcocoa/windows.h>

#include <stdio.h>
#include <stdlib.h>

static void start(void *context) {
    libcocoa_ref *window = context;
    const char *const rows[] = {"Top: 24 pt", "Right: 32 pt", "Bottom: 40 pt", "Left: 16 pt"};
    *window = libcocoa_window_create(LIBCOCOA_WINDOW_STANDARD, 360, 210, "View Insets");
    libcocoa_ref table = libcocoa_table_create(rows, sizeof(rows) / sizeof(rows[0]));
    bool attached = libcocoa_view_attach_inset(table, libcocoa_window_content(*window), 24, 32, 40, 16);
    libcocoa_release(table);
    if (!attached) {
        fputs("Could not attach the inset view.\n", stderr);
        libcocoa_release(*window);
        exit(EXIT_FAILURE);
    }
    libcocoa_window_minimum(*window, 165, 130);
    libcocoa_window_center(*window);
    libcocoa_window_focus(*window);
}

static void shutdown(void *context) {
    libcocoa_ref *window = context;
    libcocoa_release(*window);
}

int main(void) {
    libcocoa_ref window = NULL;
    const libcocoa_application_callbacks callbacks = {
        .quit_title = "Quit View Insets", .quit_after_last_window = true,
        .start = start, .shutdown = shutdown, .context = &window,
    };
    libcocoa_application_run(&callbacks);
    return EXIT_SUCCESS;
}
