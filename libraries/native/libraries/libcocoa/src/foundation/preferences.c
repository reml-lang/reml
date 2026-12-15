#include "libcocoa/preferences.h"

#include <CoreFoundation/CoreFoundation.h>

typedef struct {
    CFStringRef domain;
    CFStringRef key;
} Preference;

static CFStringRef copy_utf8(const char *text)
{
    return CFStringCreateWithCString(NULL, text, kCFStringEncodingUTF8);
}

static void release_preference(Preference preference)
{
    if (preference.domain) {
        CFRelease(preference.domain);
    }
    if (preference.key) {
        CFRelease(preference.key);
    }
}

static bool create_preference(const char *domain, const char *key, Preference *preference)
{
    if (!domain || !*domain || !key || !*key) {
        return false;
    }
    *preference = (Preference){copy_utf8(domain), copy_utf8(key)};
    if (!preference->domain || !preference->key) {
        release_preference(*preference);
        return false;
    }
    return true;
}

libcocoa_ref libcocoa_preferences_copy_string(const char *domain, const char *key)
{
    Preference preference;
    if (!create_preference(domain, key, &preference)) {
        return NULL;
    }
    CFPropertyListRef value = CFPreferencesCopyValue(preference.key, preference.domain,
        kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
    release_preference(preference);
    if (value && CFGetTypeID(value) != CFStringGetTypeID()) {
        CFRelease(value);
        return NULL;
    }
    return (libcocoa_ref)value;
}

bool libcocoa_preferences_set_string(const char *domain, const char *key, const char *value)
{
    Preference preference;
    if (!create_preference(domain, key, &preference)) {
        return false;
    }
    CFStringRef string = value ? copy_utf8(value) : NULL;
    if (value && !string) {
        release_preference(preference);
        return false;
    }

    CFPreferencesSetValue(preference.key, string, preference.domain,
        kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
    if (string) {
        CFRelease(string);
    }
    bool written = CFPreferencesSynchronize(preference.domain, kCFPreferencesCurrentUser, kCFPreferencesAnyHost);
    release_preference(preference);
    return written;
}
