#ifndef LIBCOCOA_APPKIT_MENU_H
#define LIBCOCOA_APPKIT_MENU_H

#include "../common/types.h"

#ifdef __cplusplus
extern "C" {
#endif

/* The caller owns the initialized menu. */
id NSMenu_alloc(void);
id NSMenu_initWithTitle(id menu, id title);
/* The menu retains the item. */
void NSMenu_addItem(id menu, id menuItem);

/* The caller owns the initialized menu item. */
id NSMenuItem_alloc(void);
id NSMenuItem_initWithTitle(id menuItem, id title, SEL action, id keyEquivalent);
/* The menu item retains its submenu. */
void NSMenuItem_setSubmenu(id menuItem, id submenu);

/* Returns an owned menu. Pass a non-null UTF-8 application name. */
id NSMenu_createApplicationMenu(const char* appName);

#ifdef __cplusplus
}
#endif

#endif
