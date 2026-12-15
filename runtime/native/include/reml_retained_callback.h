#ifndef REML_RETAINED_CALLBACK_H
#define REML_RETAINED_CALLBACK_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** 登録に成功し、C がトークンを保持する場合にだけ呼ぶ。 */
bool reml_retained_callback_accept_v1(void* token);
/** 新しい通知を止める。実行中の通知からも要求できる。 */
bool reml_retained_callback_request_close_v1(void* token);
/** 実行中の通知が終了し、C 側の解除を開始できる。 */
bool reml_retained_callback_ready_to_close_v1(void* token);
/** C 側が今後トークンを使わないと確認した時点で一度だけ呼ぶ。 */
bool reml_retained_callback_closed_v1(void* token);
/** 通知を見送った場合は 0、正常に復帰した場合は 1、panic で終了を要求した場合は 2。 */
int32_t reml_retained_callback_invoke_v1(void* token);

#ifdef __cplusplus
}
#endif

#endif
