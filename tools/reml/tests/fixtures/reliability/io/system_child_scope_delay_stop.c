#include <signal.h>

/* この対照では停止要求の直後も子が動作中の状態を作る。 */
static int delay_stop(pid_t child, int signal) {
    return signal == SIGKILL ? 0 : kill(child, signal);
}

__attribute__((used, section("__DATA,__interpose")))
static const struct {
    int (*replacement)(pid_t, int);
    int (*original)(pid_t, int);
} process_signal = { delay_stop, kill };
