#include "settings.h"

#include "theme.h"

#include <libcocoa/native.h>
#include <libcocoa/preferences.h>

#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static const char *const modes[] = {"system", "light", "dark"};

/* Copies a stored string, leaving the value as it was without one. */
static bool load_text(const char *domain, const char *key, char *out, size_t size)
{
    libcocoa_ref value = libcocoa_preferences_copy_string(domain, key);
    const char *text = value ? libcocoa_string_utf8(value) : NULL;
    const bool found = text && strlen(text) < size;
    if (found) memcpy(out, text, strlen(text) + 1);
    if (value) libcocoa_release(value);
    return found;
}

static void load_switch(const char *domain, const char *key, bool *out)
{
    char text[8];
    if (!load_text(domain, key, text, sizeof(text))) return;
    if (!strcmp(text, "on")) *out = true;
    if (!strcmp(text, "off")) *out = false;
}

static void load_number(const char *domain, const char *key, int minimum, int maximum, int *out)
{
    char text[16];
    if (!load_text(domain, key, text, sizeof(text))) return;
    const long number = strtol(text, NULL, 10);
    if (number >= minimum && number <= maximum) *out = (int)number;
}

static const int FONT_SIZES[] = {10, 11, 12, 13, 14, 15, 16, 18, 20, 22, 24, 28, 32};
enum { DEFAULT_FONT_SIZE = 15 };

const int *settings_font_sizes(size_t *count)
{
    *count = sizeof(FONT_SIZES) / sizeof(FONT_SIZES[0]);
    return FONT_SIZES;
}

int settings_font_step(int current, int direction)
{
    const size_t count = sizeof(FONT_SIZES) / sizeof(FONT_SIZES[0]);
    if (direction == 0) return DEFAULT_FONT_SIZE;
    if (direction > 0) {
        for (size_t i = 0; i < count; ++i) if (FONT_SIZES[i] > current) return FONT_SIZES[i];
        return current > FONT_SIZES[count - 1] ? current : FONT_SIZES[count - 1];
    }
    for (size_t i = count; i-- > 0;) if (FONT_SIZES[i] < current) return FONT_SIZES[i];
    return current < FONT_SIZES[0] ? current : FONT_SIZES[0];
}

ide_settings settings_default(void)
{
    return (ide_settings){.analysis = true, .highlight = true, .font_size = DEFAULT_FONT_SIZE, .line_percent = 160,
                          .mode = MODE_SYSTEM, .line_numbers = true, .auto_indent = true, .vim_ime = true, .vim_clipboard = true, .emacs_clipboard = true, .emacs_option_meta = true,
                          .emacs_escape_meta = true, .indent_width = 4, .repeat_delay = 300,
                          .repeat_interval = 30};
}

ide_settings settings_load(const char *domain)
{
    ide_settings settings = settings_default();
    load_switch(domain, "analysis", &settings.analysis);
    load_switch(domain, "highlight", &settings.highlight);
    load_switch(domain, "proportional", &settings.proportional);
    load_switch(domain, "ligatures", &settings.ligatures);
    load_switch(domain, "line_numbers", &settings.line_numbers);
    load_switch(domain, "auto_indent", &settings.auto_indent);
    load_switch(domain, "vim_ime", &settings.vim_ime);
    load_switch(domain, "vim_clipboard", &settings.vim_clipboard);
    load_switch(domain, "emacs_clipboard", &settings.emacs_clipboard);
    load_switch(domain, "emacs_option_meta", &settings.emacs_option_meta);
    load_switch(domain, "emacs_escape_meta", &settings.emacs_escape_meta);
    char choice[16];
    if (load_text(domain, "key_bindings", choice, sizeof(choice))) settings.keymap = !strcmp(choice, "vim") ? KEYMAP_VIM : !strcmp(choice, "emacs") ? KEYMAP_EMACS : KEYMAP_STANDARD;
    if (load_text(domain, "vim_escape", choice, sizeof(choice))) {
        settings.vim_escape = !strcmp(choice, "jj") ? VIM_ESCAPE_JJ : !strcmp(choice, "jk") ? VIM_ESCAPE_JK : VIM_ESCAPE_NONE;
    }
    load_switch(domain, "own_key_repeat", &settings.own_repeat);
    load_number(domain, "indent_width", INDENT_MIN, INDENT_MAX, &settings.indent_width);
    load_number(domain, "repeat_delay", REPEAT_DELAY_MIN, REPEAT_DELAY_MAX, &settings.repeat_delay);
    load_number(domain, "repeat_interval", REPEAT_INTERVAL_MIN, REPEAT_INTERVAL_MAX, &settings.repeat_interval);
    load_text(domain, "reml_path", settings.reml_path, sizeof(settings.reml_path));
    load_text(domain, "frontend_path", settings.frontend_path, sizeof(settings.frontend_path));
    load_text(domain, "mono_font", settings.mono_font, sizeof(settings.mono_font));
    load_text(domain, "standard_font", settings.standard_font, sizeof(settings.standard_font));
    load_number(domain, "font_size", FONT_SIZE_MIN, FONT_SIZE_MAX, &settings.font_size);
    load_number(domain, "line_height", LINE_PERCENT_MIN, LINE_PERCENT_MAX, &settings.line_percent);
    char text[32];
    if (load_text(domain, "appearance", text, sizeof(text))) {
        for (int mode = MODE_SYSTEM; mode <= MODE_DARK; ++mode) {
            if (!strcmp(text, modes[mode])) settings.mode = (ide_mode)mode;
        }
    }
    if (load_text(domain, "theme", text, sizeof(text))) settings.theme = theme_find(text);
    return settings;
}

static bool save_switch(const char *domain, const char *key, bool on)
{
    return libcocoa_preferences_set_string(domain, key, on ? "on" : "off");
}

static bool save_number(const char *domain, const char *key, int number)
{
    char text[16];
    snprintf(text, sizeof(text), "%d", number);
    return libcocoa_preferences_set_string(domain, key, text);
}

bool settings_save(const char *domain, const ide_settings *settings)
{
    const ide_mode mode = settings->mode <= MODE_DARK ? settings->mode : MODE_SYSTEM;
    bool saved = save_switch(domain, "analysis", settings->analysis);
    saved &= save_switch(domain, "highlight", settings->highlight);
    saved &= save_switch(domain, "proportional", settings->proportional);
    saved &= save_switch(domain, "ligatures", settings->ligatures);
    saved &= save_switch(domain, "line_numbers", settings->line_numbers);
    saved &= save_switch(domain, "auto_indent", settings->auto_indent);
    saved &= save_switch(domain, "vim_ime", settings->vim_ime);
    saved &= save_switch(domain, "vim_clipboard", settings->vim_clipboard);
    saved &= save_switch(domain, "emacs_clipboard", settings->emacs_clipboard);
    saved &= save_switch(domain, "emacs_option_meta", settings->emacs_option_meta);
    saved &= save_switch(domain, "emacs_escape_meta", settings->emacs_escape_meta);
    saved &= libcocoa_preferences_set_string(domain, "key_bindings", settings->keymap == KEYMAP_VIM ? "vim" : settings->keymap == KEYMAP_EMACS ? "emacs" : "standard");
    saved &= libcocoa_preferences_set_string(domain, "vim_escape",
                                             settings->vim_escape == VIM_ESCAPE_JJ ? "jj" : settings->vim_escape == VIM_ESCAPE_JK ? "jk" : "none");
    saved &= save_switch(domain, "own_key_repeat", settings->own_repeat);
    saved &= save_number(domain, "indent_width", settings->indent_width);
    saved &= save_number(domain, "repeat_delay", settings->repeat_delay);
    saved &= save_number(domain, "repeat_interval", settings->repeat_interval);
    saved &= libcocoa_preferences_set_string(domain, "reml_path", settings->reml_path);
    saved &= libcocoa_preferences_set_string(domain, "frontend_path", settings->frontend_path);
    saved &= libcocoa_preferences_set_string(domain, "mono_font", settings->mono_font);
    saved &= libcocoa_preferences_set_string(domain, "standard_font", settings->standard_font);
    saved &= save_number(domain, "font_size", settings->font_size);
    saved &= save_number(domain, "line_height", settings->line_percent);
    saved &= libcocoa_preferences_set_string(domain, "appearance", modes[mode]);
    saved &= libcocoa_preferences_set_string(domain, "theme", theme_name(settings->theme));
    return saved;
}

double settings_load_length(const char *domain, const char *name, double fallback)
{
    libcocoa_ref value = libcocoa_preferences_copy_string(domain, name);
    const char *text = value ? libcocoa_string_utf8(value) : NULL;
    const double length = text ? strtod(text, NULL) : 0;
    if (value) libcocoa_release(value);
    return length >= 1 && length <= 100000 ? length : fallback;
}

bool settings_save_length(const char *domain, const char *name, double length)
{
    char text[32];
    snprintf(text, sizeof(text), "%.0f", length);
    return libcocoa_preferences_set_string(domain, name, text);
}
