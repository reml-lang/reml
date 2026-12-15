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
extern RemlValue reml_official_observe_metric_histogram_v1(RemlValue name, RemlValue options);
extern RemlValue reml_official_observe_metric_record_v1(RemlValue histogram, RemlValue value,
                                                        RemlValue attributes);
extern RemlValue reml_official_observe_shutdown_v1(RemlValue deadline);
extern RemlValue reml_official_observe_trace_span_v1(RemlValue name, RemlValue attributes);
extern RemlValue reml_official_observe_trace_context_v1(void);
extern RemlValue reml_official_observe_trace_event_v1(RemlValue span, RemlValue name,
                                                      RemlValue attributes);
extern RemlValue reml_official_observe_trace_extract_v1(RemlValue carrier);
extern RemlValue reml_official_observe_trace_in_span_v1(RemlValue span, RemlValue callback);
extern RemlValue reml_official_observe_trace_inject_v1(RemlValue context, RemlValue carrier);
extern bool reml_official_observe_value_release_v1(RemlValue value);

static int release_once(RemlValue value) {
  return value != NULL && reml_official_observe_value_release_v1(value) ? 0 : 1;
}

int main(void) {
  RemlValue values[] = {
      reml_official_observe_bridge_diagnostic_to_log_v1(NULL),
      reml_official_observe_bridge_log_to_trace_v1(NULL),
      reml_official_observe_bridge_security_to_audit_v1(NULL),
      reml_official_observe_bridge_install_v1(NULL),
      reml_official_observe_bridge_flush_v1(NULL, NULL),
      reml_official_observe_bridge_detach_v1(NULL),
      reml_official_observe_metric_counter_v1(NULL, NULL),
      reml_official_observe_metric_add_v1(NULL, NULL, NULL),
      reml_official_observe_metric_histogram_v1(NULL, NULL),
      reml_official_observe_metric_record_v1(NULL, NULL, NULL),
      reml_official_observe_trace_span_v1(NULL, NULL),
      reml_official_observe_shutdown_v1(NULL),
      reml_official_observe_trace_context_v1(),
      reml_official_observe_trace_event_v1(NULL, NULL, NULL),
      reml_official_observe_trace_extract_v1(NULL),
      reml_official_observe_trace_inject_v1(NULL, NULL),
  };
  int failed = reml_official_observe_trace_in_span_v1(NULL, NULL) != NULL;
  for (size_t index = 0; index < sizeof(values) / sizeof(values[0]); ++index) {
    failed |= release_once(values[index]);
  }
  return failed;
}
