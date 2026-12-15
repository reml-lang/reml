#include <libcocoa/preferences.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

int main(int argc, char **argv)
{
    if (argc != 3 && argc != 4) {
        fputs("Usage: preference_text DOMAIN KEY [VALUE]\n"
              "       preference_text --remove DOMAIN KEY\n", stderr);
        return EXIT_FAILURE;
    }
    libcocoa_ref pool = libcocoa_pool_create();
    bool success;
    if (argc == 4 && strcmp(argv[1], "--remove") == 0) {
        success = libcocoa_preferences_set_string(argv[2], argv[3], NULL);
    } else if (argc == 4) {
        success = libcocoa_preferences_set_string(argv[1], argv[2], argv[3]);
    } else {
        libcocoa_ref value = libcocoa_preferences_copy_string(argv[1], argv[2]);
        const char *text = libcocoa_string_utf8(value);
        success = text && fputs(text, stdout) >= 0 && fflush(stdout) == 0;
        libcocoa_release(value);
    }
    if (!success) {
        fputs("Could not read or update the preference.\n", stderr);
    }
    libcocoa_pool_drain(pool);
    return success ? EXIT_SUCCESS : EXIT_FAILURE;
}
