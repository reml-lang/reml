#include <stdint.h>
#include <stddef.h>

typedef struct {
  const uint8_t *data;
  int64_t length;
} reml_string_t;

extern const void *reml_profile_platform_descriptor_bundle_v1(void);
extern void *reml_profile_platform_capability_v1(reml_string_t id);
extern void *reml_profile_platform_require_v1(reml_string_t id);
extern void *reml_profile_platform_close_v1(void *handle, const void *descriptor);
extern void reml_profile_platform_value_release_v1(void *value);

int main(void) {
  static const uint8_t id[] = "missing.fixture";
  const void *descriptor = reml_profile_platform_descriptor_bundle_v1();
  if (descriptor == NULL) return 10;

  void *status = reml_profile_platform_capability_v1(
      (reml_string_t){id, (int64_t)(sizeof(id) - 1)});
  if (status == NULL) return 11;
  reml_profile_platform_value_release_v1(status);

  void *required = reml_profile_platform_require_v1(
      (reml_string_t){id, (int64_t)(sizeof(id) - 1)});
  if (required == NULL) return 12;
  reml_profile_platform_value_release_v1(required);

  void *closed = reml_profile_platform_close_v1(NULL, descriptor);
  if (closed == NULL) return 13;
  reml_profile_platform_value_release_v1(closed);
  return 0;
}
