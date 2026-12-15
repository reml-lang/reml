#include <stddef.h>

extern void *reml_profile_service_http_close_v1(void *server);
extern void *reml_profile_service_http_json_v1(void *status, void *value);
extern void *reml_profile_service_http_listen_v1(void *address, void *options);
extern void *reml_profile_service_http_read_body_v1(void *request, void *limit);
extern void *reml_profile_service_http_route_v1(void *router, void *method,
                                                void *pattern, void *handler);
extern void *reml_profile_service_http_router_v1(void);
extern void *reml_profile_service_http_serve_v1(void *server, void *router,
                                                void *shutdown);
extern void *reml_profile_service_http_text_v1(void *status, void *value);
extern void reml_profile_service_value_release_v1(void *value);

static int release_checked(void *value, int code) {
  if (value == NULL) return code;
  reml_profile_service_value_release_v1(value);
  return 0;
}

int main(void) {
  int status = 0;
  if ((status = release_checked(reml_profile_service_http_close_v1(NULL), 10))) return status;
  if ((status = release_checked(reml_profile_service_http_json_v1(NULL, NULL), 11))) return status;
  if ((status = release_checked(reml_profile_service_http_listen_v1(NULL, NULL), 12))) return status;
  if ((status = release_checked(reml_profile_service_http_read_body_v1(NULL, NULL), 13))) return status;
  if ((status = release_checked(reml_profile_service_http_route_v1(NULL, NULL, NULL, NULL), 14))) return status;
  if ((status = release_checked(reml_profile_service_http_router_v1(), 15))) return status;
  if ((status = release_checked(reml_profile_service_http_serve_v1(NULL, NULL, NULL), 16))) return status;
  if ((status = release_checked(reml_profile_service_http_text_v1(NULL, NULL), 17))) return status;
  return 0;
}
