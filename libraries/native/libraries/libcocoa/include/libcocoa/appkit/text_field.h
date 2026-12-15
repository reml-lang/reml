#ifndef LIBCOCOA_APPKIT_TEXT_FIELD_H
#define LIBCOCOA_APPKIT_TEXT_FIELD_H

#include "../common/types.h"

#ifdef __cplusplus
extern "C" {
#endif

/* Takes a non-nil NSString. Returns an unowned control, or nil before macOS 10.12. */
id NSTextField_labelWithString(id value);
/* Takes a non-nil NSString. Returns an unowned editable control, or nil before macOS 10.12. */
id NSTextField_textFieldWithString(id value);

#ifdef __cplusplus
}
#endif

#endif
