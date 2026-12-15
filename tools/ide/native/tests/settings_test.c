#include "settings.h"
#include "theme.h"

#include <libcocoa/preferences.h>

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define CHECK(value) do { if (!(value)) { \
    fprintf(stderr, "%s:%d: %s\n", __FILE__, __LINE__, #value); exit(EXIT_FAILURE); } } while (0)

static const char domain[] = "dev.reml.ide.native.test";

static void forget(void)
{
    static const char *const keys[] = {"analysis", "highlight", "proportional", "ligatures", "mono_font",
        "standard_font", "font_size", "line_height", "appearance", "theme", "width",
        "line_numbers", "auto_indent", "indent_width", "own_key_repeat", "repeat_delay", "repeat_interval", "reml_path", "frontend_path"};
    for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); ++i) {
        libcocoa_preferences_set_string(domain, keys[i], NULL);
    }
}

static void appearance(void)
{
    ide_settings settings = settings_load(domain);
    CHECK(!settings.proportional && !settings.ligatures && settings.font_size == 15);
    CHECK(settings.line_percent == 160 && settings.mode == MODE_SYSTEM && settings.theme == 0);
    CHECK(!settings.mono_font[0] && !settings.standard_font[0]);

    settings.proportional = settings.ligatures = true;
    settings.font_size = 18;
    settings.line_percent = 140;
    settings.mode = MODE_LIGHT;
    settings.theme = theme_find("solarized");
    strcpy(settings.mono_font, "Menlo");
    strcpy(settings.standard_font, "ヒラギノ明朝 ProN");
    CHECK(settings_save(domain, &settings));
    const ide_settings loaded = settings_load(domain);
    CHECK(loaded.proportional && loaded.ligatures && loaded.font_size == 18 && loaded.line_percent == 140);
    CHECK(loaded.mode == MODE_LIGHT && loaded.theme == 1);
    CHECK(!strcmp(loaded.mono_font, "Menlo") && !strcmp(loaded.standard_font, settings.standard_font));

    /* Values out of range or unknown fall back. */
    CHECK(libcocoa_preferences_set_string(domain, "font_size", "900"));
    CHECK(libcocoa_preferences_set_string(domain, "line_height", "x"));
    CHECK(libcocoa_preferences_set_string(domain, "appearance", "sepia"));
    CHECK(libcocoa_preferences_set_string(domain, "theme", "gone"));
    const ide_settings broken = settings_load(domain);
    CHECK(broken.font_size == 15 && broken.line_percent == 160 && broken.mode == MODE_SYSTEM && !broken.theme);
}

static void font_steps(void)
{
    CHECK(settings_font_step(15, 1) == 16 && settings_font_step(16, 1) == 18 && settings_font_step(32, 1) == 32);
    CHECK(settings_font_step(15, -1) == 14 && settings_font_step(10, -1) == 10);
    CHECK(settings_font_step(17, 1) == 18 && settings_font_step(17, -1) == 16);   /* Between the offered. */
    CHECK(settings_font_step(48, 1) == 48 && settings_font_step(48, -1) == 32);
    CHECK(settings_font_step(8, 1) == 10 && settings_font_step(8, -1) == 8);
    CHECK(settings_font_step(28, 0) == 15 && settings_default().font_size == 15);
    size_t count;
    const int *sizes = settings_font_sizes(&count);
    CHECK(count == 13 && sizes[0] == 10 && sizes[count - 1] == 32);
}

static void editing(void)
{
    ide_settings settings = settings_load(domain);
    CHECK(settings.line_numbers && !settings.own_repeat && settings.indent_width == 4 && settings.auto_indent);
    settings.indent_width = 2;
    settings.auto_indent = false;
    CHECK(settings.repeat_delay == 300 && settings.repeat_interval == 30);
    settings.line_numbers = false;
    settings.own_repeat = true;
    settings.repeat_delay = 500;
    settings.repeat_interval = 80;
    CHECK(settings_save(domain, &settings));
    const ide_settings loaded = settings_load(domain);
    CHECK(!loaded.line_numbers && loaded.own_repeat && loaded.indent_width == 2 && !loaded.auto_indent);
    CHECK(libcocoa_preferences_set_string(domain, "indent_width", "12"));
    CHECK(settings_load(domain).indent_width == 4);
    CHECK(loaded.repeat_delay == 500 && loaded.repeat_interval == 80);
    CHECK(libcocoa_preferences_set_string(domain, "repeat_delay", "5"));
    CHECK(libcocoa_preferences_set_string(domain, "repeat_interval", "0"));
    const ide_settings broken = settings_load(domain);
    CHECK(broken.repeat_delay == 300 && broken.repeat_interval == 30);

    /* Where the tools are: empty by default, kept as written, and too long a path is dropped. */
    CHECK(!loaded.reml_path[0] && !loaded.frontend_path[0]);
    ide_settings tools = settings_load(domain);
    snprintf(tools.reml_path, sizeof(tools.reml_path), "/opt/reml/bin/reml");
    snprintf(tools.frontend_path, sizeof(tools.frontend_path), "/opt/reml/bin/reml frontend");
    CHECK(settings_save(domain, &tools));
    const ide_settings kept = settings_load(domain);
    CHECK(!strcmp(kept.reml_path, "/opt/reml/bin/reml") && !strcmp(kept.frontend_path, "/opt/reml/bin/reml frontend"));
    char long_path[TOOL_PATH_LIMIT + 8];
    memset(long_path, 'a', sizeof(long_path) - 1);
    long_path[sizeof(long_path) - 1] = '\0';
    CHECK(libcocoa_preferences_set_string(domain, "reml_path", long_path));
    CHECK(!settings_load(domain).reml_path[0]);
}

/* Relative luminance, as in WCAG. */
static double luminance(uint32_t color)
{
    double parts[3];
    for (int i = 0; i < 3; ++i) {
        const double value = ((color >> (16 - 8 * i)) & 0xff) / 255.0;
        parts[i] = value <= 0.03928 ? value / 12.92 : pow((value + 0.055) / 1.055, 2.4);
    }
    return 0.2126 * parts[0] + 0.7152 * parts[1] + 0.0722 * parts[2];
}

static double contrast(uint32_t first, uint32_t second)
{
    const double a = luminance(first), b = luminance(second);
    return a > b ? (a + 0.05) / (b + 0.05) : (b + 0.05) / (a + 0.05);
}

/* Text stays readable in every theme, and dark forms are dark. */
static void themes(void)
{
    for (int theme = 0; theme < THEME_COUNT; ++theme) {
        CHECK(theme_find(theme_name(theme)) == theme);
        for (int dark = 0; dark < 2; ++dark) {
            const ide_theme *colors = theme_get(theme, dark);
            CHECK(dark == (luminance(colors->background) < 0.2));
            CHECK(contrast(colors->foreground, colors->background) >= 4);
            CHECK(contrast(colors->foreground, colors->selection) >= 3);
            CHECK(contrast(colors->foreground, colors->tree) >= 4);
            CHECK(contrast(colors->foreground, colors->popup_selected) >= 3);
            for (int token = 1; token < HIGHLIGHT_COLORS; ++token) {
                CHECK(contrast(colors->tokens[token], colors->background) >= 2.2);
            }
        }
    }
}

int main(void)
{
    forget();
    themes();
    font_steps();
    ide_settings settings = settings_load(domain);
    CHECK(settings.analysis && settings.highlight);
    for (int choice = 0; choice < 4; ++choice) {
        settings.analysis = choice & 1;
        settings.highlight = (choice & 2) != 0;
        CHECK(settings_save(domain, &settings));
        const ide_settings loaded = settings_load(domain);
        CHECK(loaded.analysis == (bool)(choice & 1) && loaded.highlight == (bool)(choice & 2));
    }
    forget();
    appearance();
    forget();
    editing();
    CHECK(settings_load_length(domain, "width", 200) == 200);
    CHECK(settings_save_length(domain, "width", 321.4) && settings_load_length(domain, "width", 200) == 321);
    CHECK(libcocoa_preferences_set_string(domain, "width", "wide"));
    CHECK(settings_load_length(domain, "width", 200) == 200);
    CHECK(libcocoa_preferences_set_string(domain, "width", "-5"));
    CHECK(settings_load_length(domain, "width", 200) == 200);
    forget();
    return EXIT_SUCCESS;
}
