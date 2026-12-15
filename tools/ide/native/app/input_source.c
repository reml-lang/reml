#include "input_source.h"

#include <Carbon/Carbon.h>

static TISInputSourceRef remembered;

void input_source_use_ascii(void)
{
    if (remembered) return;
    TISInputSourceRef current = TISCopyCurrentKeyboardInputSource();
    if (!current) return;
    const CFBooleanRef ascii = TISGetInputSourceProperty(current, kTISPropertyInputSourceIsASCIICapable);
    if (ascii == kCFBooleanTrue) {
        CFRelease(current);
        return;
    }
    TISInputSourceRef target = TISCopyCurrentASCIICapableKeyboardInputSource();
    if (!target) {
        CFRelease(current);
        return;
    }
    if (TISSelectInputSource(target) == noErr) remembered = current;
    else CFRelease(current);
    CFRelease(target);
}

void input_source_restore(void)
{
    if (!remembered) return;
    TISSelectInputSource(remembered);
    CFRelease(remembered);
    remembered = NULL;
}
