#include <libcocoa/interface.h>

#include <stdlib.h>

static libcocoa_termination_decision cancel(void *context)
{
    (void)context;
    return LIBCOCOA_TERMINATE_CANCEL;
}

int main(void)
{
    libcocoa_ref pool = libcocoa_pool_create();
    const bool outside_run = !libcocoa_application_set_termination_callback(cancel, NULL) &&
                             !libcocoa_application_set_termination_callback(NULL, NULL) &&
                             !libcocoa_application_reply_to_termination(false) &&
                             !libcocoa_application_reply_to_termination(true);
    libcocoa_pool_drain(pool);
    return outside_run ? EXIT_SUCCESS : EXIT_FAILURE;
}
