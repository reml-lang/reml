#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>

extern void *reml_profile_system_signal_cancellation_v1(void *subscription);
extern void *reml_profile_system_signal_close_v1(void *subscription);
extern void *reml_profile_system_signal_receive_v1(void *subscription, void *cancellation);
extern void *reml_profile_system_signal_restore_v1(void *subscription, void *signal);
extern void *reml_profile_system_signal_termination_v1(void);
extern void reml_profile_system_value_release_v1(void *value);
extern void *reml_adt_payload(void *value);
extern int32_t reml_is_ctor_tag(void *value, int32_t tag);
extern void *reml_box_i64(int64_t value);
extern void inc_ref(void *value);

static int release_checked(void *value, int code) {
  if (value == NULL) return code;
  reml_profile_system_value_release_v1(value);
  return 0;
}

int main(void) {
  void *created = reml_profile_system_signal_termination_v1();
  if (created == NULL || !reml_is_ctor_tag(created, 0)) return 10;
  void *subscription = reml_adt_payload(created);
  if (subscription == NULL) return 11;

  inc_ref(subscription);
  void *cancellation = reml_profile_system_signal_cancellation_v1(subscription);
  if (cancellation == NULL) return 12;

  if (kill(getpid(), SIGTERM) != 0) return 13;
  void *received = reml_profile_system_signal_receive_v1(subscription, cancellation);
  if (received == NULL || !reml_is_ctor_tag(received, 0)) return 14;

  void *sigint_value = reml_box_i64(SIGINT);
  void *restored = reml_profile_system_signal_restore_v1(subscription, sigint_value);
  if (restored == NULL || !reml_is_ctor_tag(restored, 0)) return 15;
  reml_profile_system_value_release_v1(sigint_value);

  void *closed = reml_profile_system_signal_close_v1(subscription);
  if (closed == NULL || !reml_is_ctor_tag(closed, 0)) return 16;
  void *after_close = reml_profile_system_signal_receive_v1(subscription, cancellation);
  if (after_close == NULL || !reml_is_ctor_tag(after_close, 1)) return 17;

  int status = 0;
  if ((status = release_checked(after_close, 18))) return status;
  if ((status = release_checked(cancellation, 19))) return status;
  if ((status = release_checked(received, 20))) return status;
  if ((status = release_checked(restored, 21))) return status;
  if ((status = release_checked(closed, 22))) return status;
  if ((status = release_checked(created, 23))) return status;

  printf("owned_values_released=7 subscription_consumed=1\n");
  return 0;
}
