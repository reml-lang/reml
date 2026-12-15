#include "libcocoa/text_editor.h"
#include "text_observer.h"

extern id const NSTextViewDidChangeSelectionNotification;
extern id const NSTextDidChangeNotification;

typedef struct {
    libcocoa_callback callback;
    void *context;
} TextObserver;

static char selection_key;
static char change_key;

static void notify_observer(id observer, SEL command, id notification)
{
    (void)command;
    (void)notification;
    TextObserver state = *(TextObserver *)object_getIndexedIvars(observer);
    if (state.callback) {
        state.callback(state.context);
    }
}

static Class observer_class(void)
{
    static Class cls;
    if (cls) {
        return cls;
    }
    Class candidate = objc_allocateClassPair(objc_getClass("NSObject"), "LibcocoaTextObserver", 0);
    if (!candidate) {
        return Nil;
    }
    if (!class_addMethod(candidate, sel_registerName("libcocoaNotify:"), (IMP)notify_observer, "v@:@")) {
        objc_disposeClassPair(candidate);
        return Nil;
    }
    objc_registerClassPair(candidate);
    cls = candidate;
    return cls;
}

static bool is_text_view(libcocoa_ref view)
{
    return ((BOOL (*)(id, SEL, Class))objc_msgSend)(
        (id)view, sel_registerName("isKindOfClass:"), objc_getClass("NSTextView"));
}

bool libcocoa_text_set_observer(libcocoa_ref source, const void *key, id name,
                                libcocoa_callback callback, void *context)
{
    id view = (id)source;
    id observer = objc_getAssociatedObject(view, key);
    if (observer && callback) {
        TextObserver *state = object_getIndexedIvars(observer);
        *state = (TextObserver){callback, context};
        return true;
    }
    id center = ((id (*)(Class, SEL))objc_msgSend)(
        objc_getClass("NSNotificationCenter"), sel_registerName("defaultCenter"));
    if (!callback) {
        if (observer) {
            TextObserver *state = object_getIndexedIvars(observer);
            *state = (TextObserver){0};
            ((void (*)(id, SEL, id, id, id))objc_msgSend)(
                center, sel_registerName("removeObserver:name:object:"), observer, name, view);
            objc_setAssociatedObject(view, key, nil, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
        }
        return true;
    }

    Class cls = observer_class();
    observer = cls ? class_createInstance(cls, sizeof(TextObserver)) : nil;
    if (!observer) {
        return false;
    }
    TextObserver *state = object_getIndexedIvars(observer);
    *state = (TextObserver){callback, context};
    ((void (*)(id, SEL, id, SEL, id, id))objc_msgSend)(center,
        sel_registerName("addObserver:selector:name:object:"), observer,
        sel_registerName("libcocoaNotify:"), name, view);
    objc_setAssociatedObject(view, key, observer, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    libcocoa_release((libcocoa_ref)observer);
    return true;
}

bool libcocoa_text_editor_set_selection_callback(libcocoa_ref editor, libcocoa_callback callback, void *context)
{
    return is_text_view(editor) &&
        libcocoa_text_set_observer(editor, &selection_key, NSTextViewDidChangeSelectionNotification, callback, context);
}

bool libcocoa_text_editor_set_change_callback(libcocoa_ref editor, libcocoa_callback callback, void *context)
{
    return is_text_view(editor) &&
        libcocoa_text_set_observer(editor, &change_key, NSTextDidChangeNotification, callback, context);
}
