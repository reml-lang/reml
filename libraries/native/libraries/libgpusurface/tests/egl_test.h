#ifndef GP_EGL_TEST_H
#define GP_EGL_TEST_H
enum stage {
    SUCCESS, GET_PLATFORM, DISPLAY, INITIALIZE, BIND, CONFIG, CONTEXT,
    SURFACE, CURRENT, QUERY, SWAP, RESIZE, LOSS
};
void fail_at(enum stage stage);
unsigned outstanding(void);
unsigned swaps(void);
#endif
