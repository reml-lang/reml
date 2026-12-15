#ifndef WINDOWHOST_MACOS_INPUT_H
#define WINDOWHOST_MACOS_INPUT_H

#include <windowhost/input.h>
#include <windowhost/macos.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Borrowed until wh_input_destroy. Bind an IME bridge to this view, then pass
 * its input client below so that it receives events first. */
wh_macos_view_ref wh_macos_input_view(const wh_input *input);
/* A client built on libcocoa_text_input_create. Held weakly. NULL removes it. */
void wh_macos_input_set_text_client(wh_input *input, void *text_client);

#ifdef __cplusplus
}
#endif
#endif
