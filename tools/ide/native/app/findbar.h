#ifndef IDE_FINDBAR_H
#define IDE_FINDBAR_H

#include <stdbool.h>

#include <libcocoa/native.h>

/* The search and replace fields, made of native controls so that input
 * methods, the clipboard and undo work in them as elsewhere. The window paints
 * the background and decides where the bar is. */

typedef struct findbar findbar;

typedef struct {
    void (*changed)(void *context);              /* The query or its options. */
    void (*step)(void *context, bool backward);
    void (*replace)(void *context);
    void (*replace_all)(void *context);
    void (*close)(void *context);
} findbar_actions;

/* Adds a hidden bar to the view, over what is already there. */
findbar *findbar_create(libcocoa_ref parent, const findbar_actions *actions, void *context);
void findbar_destroy(findbar *bar);

/* Shows the bar, with or without the replacing row, and moves to the query. */
void findbar_show(findbar *bar, bool replacing);
void findbar_hide(findbar *bar);
bool findbar_shown(const findbar *bar);
/* How much room the bar needs, which is none while it is hidden. */
double findbar_height(const findbar *bar);
/* Lays the controls out in this part of the parent, in points from its top
 * left. */
void findbar_place(findbar *bar, double x, double y, double width);

void findbar_set_query(findbar *bar, const char *query);
/* Copies that the caller frees. */
char *findbar_copy_query(const findbar *bar);
char *findbar_copy_replacement(const findbar *bar);
bool findbar_match_case(const findbar *bar);
void findbar_set_status(findbar *bar, const char *status);

#endif
