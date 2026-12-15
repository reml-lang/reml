#include <stdbool.h>
#include <stddef.h>

typedef void *RemlValue;

extern RemlValue reml_official_observe_bridge_diagnostic_to_log_v1(RemlValue options);
extern RemlValue reml_official_observe_bridge_log_to_trace_v1(RemlValue options);
extern RemlValue reml_official_observe_bridge_security_to_audit_v1(RemlValue options);
extern RemlValue reml_official_observe_bridge_install_v1(RemlValue bridge);
extern RemlValue reml_official_observe_bridge_flush_v1(RemlValue handle, RemlValue deadline);
extern RemlValue reml_official_observe_bridge_detach_v1(RemlValue handle);
extern RemlValue reml_official_observe_metric_counter_v1(RemlValue name, RemlValue options);
extern RemlValue reml_official_observe_metric_add_v1(RemlValue counter, RemlValue value,
                                                     RemlValue attributes);
extern bool reml_official_observe_value_release_v1(RemlValue value);

static int release_once(RemlValue value) {
  return value != NULL && reml_official_observe_value_release_v1(value) ? 0 : 1;
}

int main(void) {
  RemlValue diagnostic = reml_official_observe_bridge_diagnostic_to_log_v1(NULL);
  RemlValue installed = reml_official_observe_bridge_install_v1(diagnostic);
  RemlValue flushed = reml_official_observe_bridge_flush_v1(NULL, NULL);
  RemlValue detached = reml_official_observe_bridge_detach_v1(NULL);
  RemlValue trace = reml_official_observe_bridge_log_to_trace_v1(NULL);
  RemlValue audit = reml_official_observe_bridge_security_to_audit_v1(NULL);
  RemlValue counter = reml_official_observe_metric_counter_v1(NULL, NULL);
  RemlValue added = reml_official_observe_metric_add_v1(NULL, NULL, NULL);

  int failed = 0;
  failed |= release_once(diagnostic);
  failed |= release_once(installed);
  failed |= release_once(flushed);
  failed |= release_once(detached);
  failed |= release_once(trace);
  failed |= release_once(audit);
  failed |= release_once(counter);
  failed |= release_once(added);
  return failed;
}
