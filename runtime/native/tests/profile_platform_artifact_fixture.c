#include <stddef.h>

extern const void *reml_profile_platform_descriptor_bundle_v1(void);
extern void *reml_profile_platform_close_v1(void *handle, const void *descriptor);
extern void reml_profile_platform_value_release_v1(void *value);

int main(void) {
  const void *descriptor = reml_profile_platform_descriptor_bundle_v1();
  if (descriptor == NULL) return 10;

  void *closed = reml_profile_platform_close_v1(NULL, descriptor);
  if (closed == NULL) return 13;
  reml_profile_platform_value_release_v1(closed);
  return 0;
}
