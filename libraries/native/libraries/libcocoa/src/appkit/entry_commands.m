#import <AppKit/AppKit.h>
#import <objc/runtime.h>

#include "libcocoa/entry.h"
#include "libcocoa/input_view.h"

/* The field editor asks the field's delegate before it acts on a key. */
@interface LibcocoaEntryCommands : NSObject <NSTextFieldDelegate> {
@public
    libcocoa_entry_command_callback callback;
    void *context;
}
@end

@implementation LibcocoaEntryCommands
- (BOOL)control:(NSControl *)control textView:(NSTextView *)textView doCommandBySelector:(SEL)selector
{
    (void)control;
    (void)textView;
    if (!callback) return NO;
    const NSEventModifierFlags flags = NSApp.currentEvent.modifierFlags;
    unsigned modifiers = 0;
    if (flags & NSEventModifierFlagShift) modifiers |= LIBCOCOA_MODIFIER_SHIFT;
    if (flags & NSEventModifierFlagControl) modifiers |= LIBCOCOA_MODIFIER_CONTROL;
    if (flags & NSEventModifierFlagOption) modifiers |= LIBCOCOA_MODIFIER_OPTION;
    if (flags & NSEventModifierFlagCommand) modifiers |= LIBCOCOA_MODIFIER_COMMAND;
    return callback(context, sel_getName(selector), modifiers);
}
@end

bool libcocoa_entry_set_command_callback(libcocoa_ref field, libcocoa_entry_command_callback callback,
                                         void *context)
{
    static char commands_key;
    NSTextField *entry = (__bridge NSTextField *)field;
    if (![entry isKindOfClass:NSTextField.class]) return false;
    LibcocoaEntryCommands *commands = objc_getAssociatedObject(entry, &commands_key);
    if (entry.delegate && entry.delegate != commands) return false;
    if (!callback) {
        if (commands) {
            commands->callback = NULL;
            entry.delegate = nil;
        }
        return true;
    }
    if (!commands) {
        commands = [LibcocoaEntryCommands new];
        objc_setAssociatedObject(entry, &commands_key, commands, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
    commands->callback = callback;
    commands->context = context;
    entry.delegate = commands;
    return true;
}
