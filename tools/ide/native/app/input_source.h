#ifndef IDE_INPUT_SOURCE_H
#define IDE_INPUT_SOURCE_H

/* The keyboard input source, which decides whether keys compose Japanese text.
 * Vim's Normal mode needs the ASCII one, and Insert mode the one that was in
 * use before. */

/* Selects the ASCII input source, remembering the current one unless it is
 * already that. */
void input_source_use_ascii(void);
/* Selects the one remembered, if any. */
void input_source_restore(void);

#endif
