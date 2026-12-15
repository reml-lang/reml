#include <libcocoa/preferences.h>

#include <CoreFoundation/CoreFoundation.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #condition); \
        return EXIT_FAILURE; \
    } \
} while (0)

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    char domain[80];
    snprintf(domain, sizeof(domain), "org.libcocoa.test-preference.%ld", (long)getpid());
    const char *key = "text";
    CHECK(!libcocoa_preferences_set_string("", key, "invalid"));
    CHECK(!libcocoa_preferences_set_string(domain, NULL, "invalid"));
    CHECK(libcocoa_preferences_set_string(domain, key, "日本語"));
    CHECK(!libcocoa_preferences_set_string(domain, key, "\xff"));
    libcocoa_ref original = libcocoa_preferences_copy_string(domain, key);
    CHECK(original && strcmp(libcocoa_string_utf8(original), "日本語") == 0);

    CHECK(libcocoa_preferences_set_string(domain, key, ""));
    libcocoa_ref current = libcocoa_preferences_copy_string(domain, key);
    CHECK(current && libcocoa_string_utf8(current)[0] == '\0');
    CHECK(strcmp(libcocoa_string_utf8(original), "日本語") == 0);
    libcocoa_release(current);
    libcocoa_release(original);

    CFStringRef app = (CFStringRef)libcocoa_string_from_utf8(domain);
    CFPreferencesSetValue(CFSTR("text"), kCFBooleanTrue, app, kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
    CHECK(CFPreferencesSynchronize(app, kCFPreferencesCurrentUser, kCFPreferencesAnyHost));
    CHECK(!libcocoa_preferences_copy_string(domain, key));
    CHECK(libcocoa_preferences_set_string(domain, key, NULL));
    CHECK(!libcocoa_preferences_copy_string(domain, key));
    libcocoa_pool_drain(pool);
    return EXIT_SUCCESS;
}
