#include <stddef.h>
#include <stdint.h>

extern const void *reml_profile_net_descriptor_bundle_v1(void);
extern void *reml_profile_net_local_bind_v1(void *name);
extern void *reml_profile_net_local_connect_v1(void *name, void *deadline);
extern void *reml_profile_net_tcp_accept_v1(void *listener, void *cancellation);
extern void *reml_profile_net_tcp_bind_v1(void *address, void *options);
extern void *reml_profile_net_tcp_close_v1(void *resource, const void *descriptor);
extern void *reml_profile_net_tcp_connect_v1(void *address, void *options);
extern void *reml_profile_net_tcp_read_v1(void *stream, size_t max_bytes,
                                         void *cancellation);
extern void *reml_profile_net_tcp_shutdown_v1(void *stream, void *direction);
extern void *reml_profile_net_tcp_write_v1(void *stream, void *bytes, void *cancellation);
extern void *reml_profile_net_udp_bind_v1(void *address, void *options);
extern void *reml_profile_net_udp_receive_from_v1(void *socket, size_t limit, void *deadline);
extern void *reml_profile_net_udp_send_to_v1(void *socket, void *bytes, void *peer, void *deadline);
extern void reml_profile_net_value_release_v1(void *value);

static int release_checked(void *value, int code) {
  if (value == NULL) return code;
  reml_profile_net_value_release_v1(value);
  return 0;
}

int main(void) {
  const void *descriptor = reml_profile_net_descriptor_bundle_v1();
  if (descriptor == NULL) return 10;
  int status = 0;
  if ((status = release_checked(reml_profile_net_local_bind_v1(NULL), 11))) return status;
  if ((status = release_checked(reml_profile_net_local_connect_v1(NULL, NULL), 12))) return status;
  if ((status = release_checked(reml_profile_net_tcp_accept_v1(NULL, NULL), 13))) return status;
  if ((status = release_checked(reml_profile_net_tcp_bind_v1(NULL, NULL), 14))) return status;
  if ((status = release_checked(reml_profile_net_tcp_close_v1(NULL, descriptor), 15))) return status;
  if ((status = release_checked(reml_profile_net_tcp_connect_v1(NULL, NULL), 16))) return status;
  if ((status = release_checked(reml_profile_net_tcp_read_v1(NULL, 1, NULL), 17))) return status;
  if ((status = release_checked(reml_profile_net_tcp_shutdown_v1(NULL, NULL), 18))) return status;
  if ((status = release_checked(reml_profile_net_tcp_write_v1(NULL, NULL, NULL), 19))) return status;
  if ((status = release_checked(reml_profile_net_udp_bind_v1(NULL, NULL), 20))) return status;
  if ((status = release_checked(reml_profile_net_udp_receive_from_v1(NULL, 1, NULL), 21))) return status;
  if ((status = release_checked(reml_profile_net_udp_send_to_v1(NULL, NULL, NULL, NULL), 22))) return status;
  return 0;
}
