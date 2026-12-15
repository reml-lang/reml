#include <stddef.h>

extern void *reml_profile_service_lifecycle_await_stopped_v1(void *controller);
extern void *reml_profile_service_lifecycle_begin_drain_v1(void *controller,
                                                           void *deadline);
extern void *reml_profile_service_lifecycle_controller_v1(void *options);
extern void *reml_profile_service_lifecycle_mark_ready_v1(void *controller);
extern void *reml_profile_service_lifecycle_readiness_v1(void *controller);
extern void *reml_profile_service_lifecycle_request_shutdown_v1(void *controller,
                                                                void *reason);
extern void *reml_profile_service_supervisor_child_v1(void *name, void *start);
extern void *reml_profile_service_supervisor_events_v1(void *supervisor);
extern void *reml_profile_service_supervisor_restart_v1(void *child,
                                                        void *strategy);
extern void *reml_profile_service_supervisor_shutdown_v1(void *supervisor,
                                                         void *deadline);
extern void *reml_profile_service_supervisor_start_child_v1(void *supervisor,
                                                            void *child);
extern void *reml_profile_service_supervisor_status_v1(void *supervisor,
                                                       void *child);
extern void *reml_profile_service_supervisor_stop_child_v1(void *supervisor,
                                                           void *child,
                                                           void *deadline);
extern void *reml_profile_service_supervisor_supervisor_v1(void *options);
extern void reml_profile_service_value_release_v1(void *value);

static int release_checked(void *value, int code) {
  if (value == NULL) return code;
  reml_profile_service_value_release_v1(value);
  return 0;
}

int main(void) {
  int status = 0;
  if ((status = release_checked(
           reml_profile_service_lifecycle_await_stopped_v1(NULL), 20)))
    return status;
  if ((status = release_checked(
           reml_profile_service_lifecycle_begin_drain_v1(NULL, NULL), 21)))
    return status;
  if ((status = release_checked(
           reml_profile_service_lifecycle_controller_v1(NULL), 22)))
    return status;
  if ((status = release_checked(
           reml_profile_service_lifecycle_mark_ready_v1(NULL), 23)))
    return status;
  if (reml_profile_service_lifecycle_readiness_v1(NULL) != NULL) return 24;
  if ((status = release_checked(
           reml_profile_service_lifecycle_request_shutdown_v1(NULL, NULL), 25)))
    return status;
  if ((status = release_checked(
           reml_profile_service_supervisor_child_v1(NULL, NULL), 26)))
    return status;
  if (reml_profile_service_supervisor_events_v1(NULL) != NULL) return 27;
  if (reml_profile_service_supervisor_restart_v1(NULL, NULL) != NULL) return 28;
  if ((status = release_checked(
           reml_profile_service_supervisor_shutdown_v1(NULL, NULL), 29)))
    return status;
  if ((status = release_checked(
           reml_profile_service_supervisor_start_child_v1(NULL, NULL), 30)))
    return status;
  if ((status = release_checked(
           reml_profile_service_supervisor_status_v1(NULL, NULL), 31)))
    return status;
  if ((status = release_checked(
           reml_profile_service_supervisor_stop_child_v1(NULL, NULL, NULL),
           32)))
    return status;
  if ((status = release_checked(
           reml_profile_service_supervisor_supervisor_v1(NULL), 33)))
    return status;
  return 0;
}
