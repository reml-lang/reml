#include "theme.h"

#include <string.h>

static const struct {
    const char *name, *title;
    ide_theme dark, light;
} themes[THEME_COUNT] = {
    {"standard", "標準",
     {.background = 0xff1e1f22, .foreground = 0xffdfe1e5, .selection = 0xff2f4f7f, .caret = 0xff9cc3ff, .found = 0xff5c4a16,
      .tokens = {0, 0xffc79bf2, 0xff9ecb7b, 0xffd9a46c, 0xff77c8d6, 0xff7f8794},
      .tree = 0xff191a1c, .status = 0xff222326, .panel = 0xff17181a, .separator = 0xff3a3d42,
      .current = 0xff2c3440, .popup = 0xff2a2c31, .popup_selected = 0xff2f4f7f,
      .dim = 0xff8a8f98, .error = 0xffff8080, .warning = 0xffe8c06a, .location = 0xff7fb4ff},
     {.background = 0xffffffff, .foreground = 0xff1f2328, .selection = 0xffb6d7ff, .caret = 0xff0a64d8, .found = 0xfffff1a8,
      .tokens = {0, 0xff8b2fc9, 0xff2a6f2e, 0xff9a4d00, 0xff00707e, 0xff6e7781},
      .tree = 0xfff3f4f6, .status = 0xffebedf0, .panel = 0xfff6f8fa, .separator = 0xffd0d7de,
      .current = 0xffd8e6f8, .popup = 0xfff0f2f5, .popup_selected = 0xffc4dafc,
      .dim = 0xff5c646d, .error = 0xffc62828, .warning = 0xff855d00, .location = 0xff0a5ec2}},
    /* Ethan Schoonover's Solarized colours. */
    {"solarized", "Solarized",
     {.background = 0xff002b36, .foreground = 0xff93a1a1, .selection = 0xff114f5e, .caret = 0xff268bd2, .found = 0xff3d4a1a,
      .tokens = {0, 0xff859900, 0xff2aa198, 0xffd33682, 0xffb58900, 0xff657b83},
      .tree = 0xff00252f, .status = 0xff073642, .panel = 0xff00222b, .separator = 0xff0f4552,
      .current = 0xff0a4250, .popup = 0xff073642, .popup_selected = 0xff114f5e,
      .dim = 0xff839496, .error = 0xffdc322f, .warning = 0xffb58900, .location = 0xff268bd2},
     {.background = 0xfffdf6e3, .foreground = 0xff586e75, .selection = 0xffddd6c1, .caret = 0xff268bd2, .found = 0xfff3e3a1,
      .tokens = {0, 0xff859900, 0xff2aa198, 0xffd33682, 0xffb58900, 0xff93a1a1},
      .tree = 0xfff5eeda, .status = 0xffeee8d5, .panel = 0xfff7f0dd, .separator = 0xffd9d2bd,
      .current = 0xffe4ddc8, .popup = 0xffeee8d5, .popup_selected = 0xffd9d2bd,
      .dim = 0xff657b83, .error = 0xffdc322f, .warning = 0xff8d6a00, .location = 0xff1f6fa8}},
    {"contrast", "高コントラスト",
     {.background = 0xff000000, .foreground = 0xffffffff, .selection = 0xff1f4fa0, .caret = 0xffffe14d, .found = 0xff6b5200,
      .tokens = {0, 0xffe0b0ff, 0xffa8f28a, 0xffffc27a, 0xff8ae9f7, 0xffb4bcc8},
      .tree = 0xff0b0b0b, .status = 0xff1a1a1a, .panel = 0xff0b0b0b, .separator = 0xff7a7a7a,
      .current = 0xff1c3a6e, .popup = 0xff161616, .popup_selected = 0xff1f4fa0,
      .dim = 0xffc8c8c8, .error = 0xffff9a9a, .warning = 0xffffd666, .location = 0xff9ecbff},
     {.background = 0xffffffff, .foreground = 0xff000000, .selection = 0xffa8ccff, .caret = 0xff0040c0, .found = 0xffffe680,
      .tokens = {0, 0xff6a00a8, 0xff145a18, 0xff7a3500, 0xff004f5a, 0xff4a4f57},
      .tree = 0xfff2f2f2, .status = 0xffe4e4e4, .panel = 0xfff7f7f7, .separator = 0xff707070,
      .current = 0xffc5dbff, .popup = 0xfff2f2f2, .popup_selected = 0xffa8ccff,
      .dim = 0xff3d3d3d, .error = 0xff9b0000, .warning = 0xff5c4100, .location = 0xff00418a}},
};

static int known(int theme) { return theme >= 0 && theme < THEME_COUNT ? theme : 0; }

const ide_theme *theme_get(int theme, bool dark)
{
    return dark ? &themes[known(theme)].dark : &themes[known(theme)].light;
}

const char *theme_title(int theme) { return themes[known(theme)].title; }
const char *theme_name(int theme) { return themes[known(theme)].name; }

int theme_find(const char *name)
{
    for (int i = 0; name && i < THEME_COUNT; ++i) {
        if (!strcmp(name, themes[i].name)) return i;
    }
    return 0;
}
