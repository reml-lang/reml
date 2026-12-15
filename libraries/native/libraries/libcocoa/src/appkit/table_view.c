#include "libcocoa/table_view.h"
#include "libcocoa/appkit/control.h"
#include "libcocoa/appkit/text_field.h"
#include "libcocoa/common/objc_utils.h"
#include "color_internal.h"

#include <limits.h>
#include <math.h>

static char rowsKey;
static char delegateKey;
static char headerKey;

typedef struct {
    libcocoa_table_selection_callback callback;
    void *context;
    bool replacingRows;
    libcocoa_table_activation_callback activate;
    void *activationContext;
    libcocoa_table_sort_callback sort;
    void *sortContext;
} TableRegistration;

static id objectProperty(id object, const char *selector) {
    return ((id (*)(id, SEL))objc_msgSend)(object, sel_registerName(selector));
}

static void setObjectProperty(id object, const char *selector, id value) {
    ((void (*)(id, SEL, id))objc_msgSend)(object, sel_registerName(selector), value);
}

static void setBoolProperty(id object, const char *selector, BOOL value) {
    ((void (*)(id, SEL, BOOL))objc_msgSend)(object, sel_registerName(selector), value);
}

static id tableDocument(libcocoa_ref table) {
    id scroll = (id)table;
    if (!((BOOL (*)(id, SEL, Class))objc_msgSend)(scroll, sel_registerName("isKindOfClass:"),
            objc_getClass("NSScrollView"))) {
        return nil;
    }
    id document = objectProperty(scroll, "documentView");
    return objc_getAssociatedObject(document, &delegateKey) ? document : nil;
}

static NSInteger numberOfRows(id self, SEL command, id table) {
    (void)self;
    (void)command;
    return CFArrayGetCount((CFArrayRef)objc_getAssociatedObject(table, &rowsKey));
}

static CFStringRef rowText(id table, size_t row) {
    if (!table) return NULL;
    CFArrayRef rows = (CFArrayRef)objc_getAssociatedObject(table, &rowsKey);
    if (!rows || row >= (size_t)CFArrayGetCount(rows)) return NULL;
    return CFArrayGetValueAtIndex(rows, (CFIndex)row);
}

libcocoa_ref libcocoa_table_copy_row_text(libcocoa_ref table, size_t row) {
    return libcocoa_retain((libcocoa_ref)rowText(tableDocument(table), row));
}

static id typeSelectString(id self, SEL command, id table, id column, NSInteger row) {
    (void)self;
    (void)command;
    (void)column;
    return row >= 0 ? (id)rowText(table, (size_t)row) : nil;
}

static id viewForRow(id self, SEL command, id table, id column, NSInteger row) {
    (void)command;
    if (column == nil || row < 0) return nil;
    id text = (id)rowText(table, (size_t)row);
    if (!text) return nil;

    id identifier = objectProperty(column, "identifier");
    id cell = ((id (*)(id, SEL, id, id))objc_msgSend)(table,
        sel_registerName("makeViewWithIdentifier:owner:"), identifier, self);
    if (cell == nil) {
        cell = NSTextField_labelWithString(text);
        setObjectProperty(cell, "setIdentifier:", identifier);
    } else {
        NSControl_setStringValue(cell, text);
    }
    return cell;
}

static NSInteger selectedRow(id table) {
    return ((NSInteger (*)(id, SEL))objc_msgSend)(table, sel_registerName("selectedRow"));
}

static NSUInteger indexCount(id indexes) {
    return ((NSUInteger (*)(id, SEL))objc_msgSend)(indexes, sel_registerName("count"));
}

static void notifySelection(id delegate, id table) {
    TableRegistration registration = *(TableRegistration *)object_getIndexedIvars(delegate);
    if (registration.callback && !registration.replacingRows) {
        registration.callback(registration.context, selectedRow(table));
    }
}

static void selectionDidChange(id self, SEL command, id notification) {
    (void)command;
    notifySelection(self, objectProperty(notification, "object"));
}

static void activateRow(id self, SEL command, id table) {
    (void)command;
    TableRegistration *registration = object_getIndexedIvars(self);
    NSInteger row = ((NSInteger (*)(id, SEL))objc_msgSend)(table, sel_registerName("clickedRow"));
    if (registration->activate && !registration->replacingRows &&
        row >= 0 && row < numberOfRows(nil, NULL, table)) {
        registration->activate(registration->activationContext, (size_t)row);
    }
}

static void sortDescriptorsDidChange(id self, SEL command, id table, id previous) {
    (void)command;
    (void)previous;
    TableRegistration *registration = object_getIndexedIvars(self);
    id descriptor = objectProperty(objectProperty(table, "sortDescriptors"), "firstObject");
    if (registration->sort && descriptor) {
        BOOL ascending = ((BOOL (*)(id, SEL))objc_msgSend)(descriptor, sel_registerName("ascending"));
        registration->sort(registration->sortContext, ascending);
    }
}

static Class tableDelegateClass(void) {
    static Class cls;
    if (cls != Nil) {
        return cls;
    }
    Class candidate = objc_allocateClassPair(objc_getClass("NSObject"), "LibcocoaTableDelegate", 0);
    if (candidate == Nil) {
        return Nil;
    }
    if (!class_addMethod(candidate, sel_registerName("numberOfRowsInTableView:"), (IMP)numberOfRows, "q@:@") ||
        !class_addMethod(candidate, sel_registerName("tableView:viewForTableColumn:row:"), (IMP)viewForRow, "@@:@@q") ||
        !class_addMethod(candidate, sel_registerName("tableView:typeSelectStringForTableColumn:row:"),
            (IMP)typeSelectString, "@@:@@q") ||
        !class_addMethod(candidate, sel_registerName("tableViewSelectionDidChange:"), (IMP)selectionDidChange, "v@:@") ||
        !class_addMethod(candidate, sel_registerName("libcocoaActivateRow:"), (IMP)activateRow, "v@:@") ||
        !class_addMethod(candidate, sel_registerName("tableView:sortDescriptorsDidChange:"),
            (IMP)sortDescriptorsDidChange, "v@:@@")) {
        objc_disposeClassPair(candidate);
        return Nil;
    }
    objc_registerClassPair(candidate);
    cls = candidate;
    return cls;
}

static id createView(const char *className, CGRect frame) {
    id view = objectProperty((id)objc_getClass(className), "alloc");
    return ((id (*)(id, SEL, CGRect))objc_msgSend)(view, sel_registerName("initWithFrame:"), frame);
}

static CFMutableArrayRef copyRows(const char *const *rows, size_t count) {
    if ((rows == NULL && count != 0) || count > LONG_MAX) {
        return NULL;
    }
    CFMutableArrayRef values = CFArrayCreateMutable(NULL, 0, &kCFTypeArrayCallBacks);
    if (values == NULL) {
        return NULL;
    }
    for (size_t i = 0; i < count; ++i) {
        CFStringRef value = rows[i] == NULL ? NULL : CFStringCreateWithCString(NULL, rows[i], kCFStringEncodingUTF8);
        if (value == NULL) {
            CFRelease(values);
            return NULL;
        }
        CFArrayAppendValue(values, value);
        CFRelease(value);
    }
    return values;
}

static void setRows(id table, CFMutableArrayRef values) {
    objc_setAssociatedObject(table, &rowsKey, (id)values, OBJC_ASSOCIATION_RETAIN_NONATOMIC);
}

libcocoa_ref libcocoa_table_create(const char *const *rows, size_t count) {
    if (class_getClassMethod(objc_getClass("NSTextField"), sel_registerName("labelWithString:")) == NULL) {
        return NULL;
    }
    Class cls = tableDelegateClass();
    if (cls == Nil) {
        return NULL;
    }
    CFMutableArrayRef values = copyRows(rows, count);
    if (!values) {
        return NULL;
    }

    CGRect frame = CGRectMake(0, 0, 200, 120);
    id scroll = createView("NSScrollView", frame);
    id table = createView("NSTableView", frame);
    id delegate = class_createInstance(cls, sizeof(TableRegistration));
    id identifier = (id)CFSTR("Text");
    id column = objectProperty((id)objc_getClass("NSTableColumn"), "alloc");
    column = ((id (*)(id, SEL, id))objc_msgSend)(column, sel_registerName("initWithIdentifier:"), identifier);
    if (scroll == nil || table == nil || delegate == nil || column == nil) {
        ObjC_release(scroll);
        ObjC_release(table);
        ObjC_release(delegate);
        ObjC_release(column);
        CFRelease(values);
        return NULL;
    }

    setRows(table, values);
    CFRelease(values);
    objc_setAssociatedObject(table, &delegateKey, delegate, OBJC_ASSOCIATION_RETAIN_NONATOMIC);

    setObjectProperty(table, "addTableColumn:", column);
    objc_setAssociatedObject(table, &headerKey, objectProperty(table, "headerView"), OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    setObjectProperty(table, "setHeaderView:", nil);
    setBoolProperty(table, "setAllowsEmptySelection:", YES);
    setBoolProperty(table, "setAllowsMultipleSelection:", NO);
    const NSUInteger widthSizable = 1 << 1; /* NSViewWidthSizable */
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(table, sel_registerName("setAutoresizingMask:"), widthSizable);
    setObjectProperty(table, "setDelegate:", delegate);
    setObjectProperty(table, "setDataSource:", delegate);

    setBoolProperty(scroll, "setHasVerticalScroller:", YES);
    setObjectProperty(scroll, "setDocumentView:", table);
    ((void (*)(id, SEL))objc_msgSend)(table, sel_registerName("reloadData"));
    ObjC_release(column);
    ObjC_release(delegate);
    ObjC_release(table);
    return (libcocoa_ref)scroll;
}

bool libcocoa_table_set_column_title(libcocoa_ref table, const char *title) {
    id document = tableDocument(table);
    if (!document) {
        return false;
    }
    if (!title || !*title) {
        setObjectProperty(document, "setHeaderView:", nil);
        return true;
    }
    id column = objectProperty(objectProperty(document, "tableColumns"), "firstObject");
    id header = objectProperty(document, "headerView");
    if (!header) header = objc_getAssociatedObject(document, &headerKey);
    if (!column || !header) {
        return false;
    }
    CFStringRef name = CFStringCreateWithCString(NULL, title, kCFStringEncodingUTF8);
    if (!name) {
        return false;
    }
    setObjectProperty(column, "setTitle:", (id)name);
    CFRelease(name);
    if (!objectProperty(document, "headerView")) {
        setObjectProperty(document, "setHeaderView:", header);
    }
    setBoolProperty(header, "setNeedsDisplay:", YES);
    return true;
}

bool libcocoa_table_set_style(libcocoa_ref table, libcocoa_table_style style) {
    id document = tableDocument(table);
    SEL setter = sel_registerName("setStyle:");
    if (!document || style < LIBCOCOA_TABLE_STYLE_AUTOMATIC || style > LIBCOCOA_TABLE_STYLE_PLAIN ||
        !class_getInstanceMethod(object_getClass(document), setter)) return false;
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(document, setter, style);
    return true;
}

bool libcocoa_table_set_row_height(libcocoa_ref table, double height) {
    id document = tableDocument(table);
    if (!document || !isfinite(height) || height < 1) {
        return false;
    }
    const NSInteger custom = 0; /* NSTableViewRowSizeStyleCustom */
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(document, sel_registerName("setRowSizeStyle:"), custom);
    ((void (*)(id, SEL, CGFloat))objc_msgSend)(document, sel_registerName("setRowHeight:"), height);
    return true;
}

bool libcocoa_table_set_row_spacing(libcocoa_ref table, double spacing) {
    id document = tableDocument(table);
    if (!document || !isfinite(spacing) || spacing < 0) return false;
    CGSize size = ((CGSize (*)(id, SEL))objc_msgSend)(document, sel_registerName("intercellSpacing"));
    size.height = spacing;
    ((void (*)(id, SEL, CGSize))objc_msgSend)(document, sel_registerName("setIntercellSpacing:"), size);
    return true;
}

bool libcocoa_table_set_alternating_rows(libcocoa_ref table, bool enabled) {
    id document = tableDocument(table);
    if (!document) {
        return false;
    }
    setBoolProperty(document, "setUsesAlternatingRowBackgroundColors:", enabled);
    return true;
}

bool libcocoa_table_set_selection_highlight(libcocoa_ref table, bool visible) {
    id document = tableDocument(table);
    if (!document) return false;
    enum { highlight_none = -1, highlight_regular = 0 };
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(document, sel_registerName("setSelectionHighlightStyle:"),
        visible ? highlight_regular : highlight_none);
    return true;
}

bool libcocoa_table_set_row_separators(libcocoa_ref table, libcocoa_table_row_separators style) {
    id document = tableDocument(table);
    if (!document || style < LIBCOCOA_TABLE_NO_SEPARATORS || style > LIBCOCOA_TABLE_DASHED_SEPARATORS) {
        return false;
    }
    const NSUInteger solid = 1 << 1;  /* NSTableViewSolidHorizontalGridLineMask */
    const NSUInteger dashed = 1 << 3; /* NSTableViewDashedHorizontalGridLineMask */
    NSUInteger mask = ((NSUInteger (*)(id, SEL))objc_msgSend)(document, sel_registerName("gridStyleMask"));
    mask &= ~(solid | dashed);
    if (style == LIBCOCOA_TABLE_SOLID_SEPARATORS) mask |= solid;
    if (style == LIBCOCOA_TABLE_DASHED_SEPARATORS) mask |= dashed;
    ((void (*)(id, SEL, NSUInteger))objc_msgSend)(document, sel_registerName("setGridStyleMask:"), mask);
    return true;
}

bool libcocoa_table_set_sort_callback(libcocoa_ref table, libcocoa_table_sort_callback callback, void *context) {
    id document = tableDocument(table);
    id column = objectProperty(objectProperty(document, "tableColumns"), "firstObject");
    if (!column) {
        return false;
    }
    id prototype = nil;
    if (callback) {
        prototype = ((id (*)(id, SEL, id, BOOL, SEL))objc_msgSend)((id)objc_getClass("NSSortDescriptor"),
            sel_registerName("sortDescriptorWithKey:ascending:selector:"),
            objectProperty(column, "identifier"), YES, sel_registerName("compare:"));
        if (!prototype) return false;
    }
    id delegate = objc_getAssociatedObject(document, &delegateKey);
    TableRegistration *registration = object_getIndexedIvars(delegate);
    registration->sort = callback;
    registration->sortContext = callback ? context : NULL;
    setObjectProperty(column, "setSortDescriptorPrototype:", prototype);
    if (!callback) {
        setObjectProperty(document, "setSortDescriptors:", objectProperty((id)objc_getClass("NSArray"), "array"));
    }
    return true;
}

bool libcocoa_table_replace_rows(libcocoa_ref table, const char *const *rows, size_t count) {
    id document = objectProperty((id)table, "documentView");
    id delegate = objc_getAssociatedObject(document, &delegateKey);
    TableRegistration *registration = object_getIndexedIvars(delegate);
    if (!registration || registration->replacingRows) {
        return false;
    }
    CFMutableArrayRef values = copyRows(rows, count);
    if (!values) {
        return false;
    }
    bool cleared = selectedRow(document) != -1;
    registration->replacingRows = true;
    setObjectProperty(document, "deselectAll:", nil);
    setRows(document, values);
    CFRelease(values);
    ((void (*)(id, SEL))objc_msgSend)(document, sel_registerName("reloadData"));
    bool selectFirst = count > 0 &&
        !((BOOL (*)(id, SEL))objc_msgSend)(document, sel_registerName("allowsEmptySelection"));
    if (selectFirst) {
        libcocoa_table_select_row(table, 0);
    }
    registration->replacingRows = false;
    if (cleared || selectFirst) {
        notifySelection(delegate, document);
    }
    return true;
}

bool libcocoa_table_set_row_text(libcocoa_ref table, size_t row, const char *text) {
    id document = tableDocument(table);
    if (!text || !rowText(document, row)) return false;
    id delegate = objc_getAssociatedObject(document, &delegateKey);
    TableRegistration *registration = object_getIndexedIvars(delegate);
    if (registration->replacingRows) return false;
    libcocoa_ref replacement = libcocoa_string_from_utf8(text);
    if (!replacement) return false;
    Class indexSet = objc_getClass("NSIndexSet");
    SEL atIndex = sel_registerName("indexSetWithIndex:");
    id rows = ((id (*)(Class, SEL, NSUInteger))objc_msgSend)(indexSet, atIndex, row);
    id column = ((id (*)(Class, SEL, NSUInteger))objc_msgSend)(indexSet, atIndex, 0);
    if (!rows || !column) return false;

    CFMutableArrayRef values = (CFMutableArrayRef)objc_getAssociatedObject(document, &rowsKey);
    CFArraySetValueAtIndex(values, (CFIndex)row, replacement);
    ((void (*)(id, SEL, id, id))objc_msgSend)(document, sel_registerName("reloadDataForRowIndexes:columnIndexes:"),
        rows, column);
    return true;
}

size_t libcocoa_table_row_count(libcocoa_ref table) {
    id document = tableDocument(table);
    return (size_t)((NSInteger (*)(id, SEL))objc_msgSend)(document, sel_registerName("numberOfRows"));
}

ptrdiff_t libcocoa_table_selected_row(libcocoa_ref table) {
    id document = tableDocument(table);
    return document ? selectedRow(document) : -1;
}

bool libcocoa_table_set_selection_callback(libcocoa_ref table,
                                          libcocoa_table_selection_callback callback, void *context) {
    id document = objectProperty((id)table, "documentView");
    id delegate = objc_getAssociatedObject(document, &delegateKey);
    TableRegistration *registration = object_getIndexedIvars(delegate);
    if (!registration) {
        return false;
    }
    registration->callback = callback;
    registration->context = callback ? context : NULL;
    return true;
}

bool libcocoa_table_set_activation_callback(libcocoa_ref table,
                                           libcocoa_table_activation_callback callback, void *context) {
    id document = tableDocument(table);
    id delegate = objc_getAssociatedObject(document, &delegateKey);
    if (!delegate) {
        return false;
    }
    TableRegistration *registration = object_getIndexedIvars(delegate);
    registration->activate = callback;
    registration->activationContext = callback ? context : NULL;
    SEL action = sel_registerName("libcocoaActivateRow:");
    void (*setDoubleAction)(id, SEL, SEL) = (void (*)(id, SEL, SEL))objc_msgSend;
    SEL setter = sel_registerName("setDoubleAction:");
    if (callback) {
        setObjectProperty(document, "setTarget:", delegate);
        setDoubleAction(document, setter, action);
    } else if (objectProperty(document, "target") == delegate &&
               ((SEL (*)(id, SEL))objc_msgSend)(document, sel_registerName("doubleAction")) == action) {
        setDoubleAction(document, setter, NULL);
        setObjectProperty(document, "setTarget:", nil);
    }
    return true;
}

bool libcocoa_table_select_row(libcocoa_ref table, ptrdiff_t row) {
    if (row < -1) {
        return false;
    }
    if (row == -1) {
        return libcocoa_table_select_rows(table, NULL, 0);
    }
    size_t index = (size_t)row;
    return libcocoa_table_select_rows(table, &index, 1);
}

bool libcocoa_table_set_type_select(libcocoa_ref table, bool enabled) {
    id document = tableDocument(table);
    if (!document) return false;
    setBoolProperty(document, "setAllowsTypeSelect:", enabled);
    return true;
}

bool libcocoa_table_set_multiple_selection(libcocoa_ref table, bool allowed) {
    id document = tableDocument(table);
    if (!document) {
        return false;
    }
    if (!allowed && indexCount(objectProperty(document, "selectedRowIndexes")) > 1) {
        libcocoa_table_select_row(table, selectedRow(document));
    }
    setBoolProperty(document, "setAllowsMultipleSelection:", allowed);
    return true;
}

bool libcocoa_table_select_rows(libcocoa_ref table, const size_t *rows, size_t count) {
    id document = tableDocument(table);
    if (!document || (!rows && count) || count > LONG_MAX) {
        return false;
    }
    if (count == 0) {
        if (selectedRow(document) >= 0 &&
            !((BOOL (*)(id, SEL))objc_msgSend)(document, sel_registerName("allowsEmptySelection"))) {
            return false;
        }
        setObjectProperty(document, "deselectAll:", nil);
        return true;
    }
    size_t limit = (size_t)numberOfRows(nil, NULL, document);
    id indexes = objectProperty((id)objc_getClass("NSMutableIndexSet"), "indexSet");
    SEL add = sel_registerName("addIndex:");
    for (size_t i = 0; i < count; ++i) {
        if (rows[i] >= limit) return false;
        ((void (*)(id, SEL, NSUInteger))objc_msgSend)(indexes, add, rows[i]);
    }
    if (indexCount(indexes) > 1 &&
        !((BOOL (*)(id, SEL))objc_msgSend)(document, sel_registerName("allowsMultipleSelection"))) {
        return false;
    }
    ((void (*)(id, SEL, id, BOOL))objc_msgSend)(document, sel_registerName("selectRowIndexes:byExtendingSelection:"),
        indexes, NO);
    return true;
}

size_t libcocoa_table_selected_rows(libcocoa_ref table, size_t *rows, size_t capacity) {
    id indexes = objectProperty(tableDocument(table), "selectedRowIndexes");
    NSUInteger count = indexCount(indexes);
    if (rows && capacity && count) {
        ((NSUInteger (*)(id, SEL, NSUInteger *, NSUInteger, void *))objc_msgSend)(
            indexes, sel_registerName("getIndexes:maxCount:inIndexRange:"),
            rows, capacity < count ? capacity : count, NULL);
    }
    return count;
}

libcocoa_ref libcocoa_table_copy_selected_texts(libcocoa_ref table) {
    id document = tableDocument(table);
    if (!document) return NULL;
    id indexes = objectProperty(document, "selectedRowIndexes");
    CFMutableArrayRef texts = CFArrayCreateMutable(NULL, 0, &kCFTypeArrayCallBacks);
    if (!texts) return NULL;
    NSUInteger row = ((NSUInteger (*)(id, SEL))objc_msgSend)(indexes, sel_registerName("firstIndex"));
    SEL next = sel_registerName("indexGreaterThanIndex:");
    for (NSUInteger count = indexCount(indexes); count > 0; --count) {
        CFStringRef value = rowText(document, row);
        if (!value) {
            CFRelease(texts);
            return NULL;
        }
        CFArrayAppendValue(texts, value);
        row = ((NSUInteger (*)(id, SEL, NSUInteger))objc_msgSend)(indexes, next, row);
    }
    return (libcocoa_ref)texts;
}

bool libcocoa_table_reveal_row(libcocoa_ref table, ptrdiff_t row) {
    id document = tableDocument(table);
    if (!document || row < 0 || row >= numberOfRows(nil, NULL, document)) {
        return false;
    }
    ((void (*)(id, SEL, NSInteger))objc_msgSend)(document, sel_registerName("scrollRowToVisible:"), row);
    return true;
}

libcocoa_table_row_range libcocoa_table_visible_rows(libcocoa_ref table) {
    id document = tableDocument(table);
    if (!document) return (libcocoa_table_row_range){0, 0};
    SEL visibleRect = sel_registerName("visibleRect");
#if defined(__x86_64__)
    CGRect rect = ((CGRect (*)(id, SEL))objc_msgSend_stret)(document, visibleRect);
#else
    CGRect rect = ((CGRect (*)(id, SEL))objc_msgSend)(document, visibleRect);
#endif
    typedef struct { NSUInteger location, length; } NativeRange;
    NativeRange range = ((NativeRange (*)(id, SEL, CGRect))objc_msgSend)(
        document, sel_registerName("rowsInRect:"), rect);
    size_t limit = (size_t)numberOfRows(nil, NULL, document);
    if (range.length == 0 || range.location >= limit) return (libcocoa_table_row_range){0, 0};
    size_t available = limit - range.location;
    return (libcocoa_table_row_range){range.location, range.length < available ? range.length : available};
}

static bool setTableColor(libcocoa_ref table, const libcocoa_rgba *color, const char *setter, const char *defaultColor) {
    id document = tableDocument(table);
    if (!document) {
        return false;
    }
    id native = color ? libcocoa_color_make_srgb(*color) : objectProperty((id)objc_getClass("NSColor"), defaultColor);
    if (!native) {
        return false;
    }
    setObjectProperty(document, setter, native);
    return true;
}

bool libcocoa_table_set_grid_color(libcocoa_ref table, const libcocoa_rgba *color) {
    return setTableColor(table, color, "setGridColor:", "gridColor");
}

bool libcocoa_table_set_empty_selection_allowed(libcocoa_ref table, bool allowed) {
    id document = tableDocument(table);
    if (!document) {
        return false;
    }
    setBoolProperty(document, "setAllowsEmptySelection:", allowed);
    if (!allowed && selectedRow(document) < 0 && numberOfRows(nil, NULL, document) > 0) {
        return libcocoa_table_select_row(table, 0);
    }
    return true;
}

bool libcocoa_table_set_background_color(libcocoa_ref table, const libcocoa_rgba *color) {
    return setTableColor(table, color, "setBackgroundColor:", "controlBackgroundColor");
}
