#include <pthread.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

/* 戻り値を広い整数にしてから比べる。小さい整数の上位ビットが正しくないと一致しない。 */
int check_i8(int8_t (*f)(int8_t, int8_t)) { return (int)f(-100, -20) == -120 && (int)f(100, 27) == 127; }
int check_u8(uint8_t (*f)(uint8_t, uint8_t)) { return (int)f(200, 55) == 255; }
int check_i16(int16_t (*f)(int16_t, int16_t)) { return (int)f(-30000, -2000) == -32000; }
int check_u16(uint16_t (*f)(uint16_t, uint16_t)) { return (int)f(60000, 5000) == 65000; }
int check_i32(int32_t (*f)(int32_t, int32_t)) { return (int64_t)f(-2000000000, -7) == -2000000007; }
int check_u32(uint32_t (*f)(uint32_t, uint32_t)) { return (uint64_t)f(4000000000u, 7) == 4000000007u; }
int check_i64(int64_t (*f)(int64_t, int64_t)) { return f(INT64_MIN + 1, -1) == INT64_MIN; }
int check_u64(uint64_t (*f)(uint64_t, uint64_t)) { return f(UINT64_MAX - 1, 1) == UINT64_MAX; }
int check_f32(float (*f)(float, float)) { return f(1.25f, 2.5f) == 3.75f; }
int check_f64(double (*f)(double, double)) { return f(1.25, 2.5) == 3.75; }
int check_bool(bool (*f)(bool)) { return (int)f(true) == 0 && (int)f(false) == 1; }
int check_pointer(uint8_t *(*f)(uint8_t *)) { uint8_t bytes[2]; return f(bytes) == bytes + 1; }
int check_nullable(uint8_t *(*f)(uint8_t *)) { uint8_t byte; return f(NULL) == NULL && f(&byte) == &byte; }
int check_unit(void (*f)(int64_t *)) { int64_t value = 1; f(&value); return value == 42; }
int check_none(int64_t (*f)(void)) { return f() == 42; }

/* 整数と浮動小数点の両方を、レジスタに入りきらない数だけ渡す。 */
typedef double (*many)(int8_t, double, int16_t, float, int32_t, double, int64_t, float, uint8_t, double,
                       uint16_t, float, uint32_t, double, uint64_t, float, int8_t, double, bool, float,
                       int16_t, double, const int64_t *, double);
int check_many(many f) {
    int64_t last = 1000000;
    return f(-1, 0.5, -2, 1.5f, -3, 2.5, -4, 3.5f, 5, 4.5, 6, 5.5f, 7, 6.5, 8, 7.5f, -9, 8.5, true,
             9.5f, -10, 10.5, &last, 11.5) == 1000574.0;
}

int64_t apply(int64_t (*f)(int64_t), int64_t value) { return f(value); }
int same_address(int64_t (*a)(int64_t), int64_t (*b)(int64_t)) { return a == b; }
int64_t (*twice_in_c(void))(int64_t);
static int64_t twice(int64_t value) { return value * 2; }
int64_t (*twice_in_c(void))(int64_t) { return twice; }

struct job { int64_t (*f)(int64_t); int64_t value; int64_t count; };
static void *work(void *raw) {
    struct job *job = raw;
    int64_t sum = 0;
    for (int64_t i = 0; i < job->count; i++) sum += job->f(job->value + i);
    job->value = sum;
    return NULL;
}
/* 同時に `threads` 本のスレッドを作り、それぞれ `count` 回ずつ呼ぶ。これを `rounds` 回繰り返す。 */
int64_t on_threads(int64_t (*f)(int64_t), int64_t threads, int64_t count, int64_t rounds) {
    int64_t sum = 0;
    for (int64_t round = 0; round < rounds; round++) {
        pthread_t ids[16];
        struct job jobs[16];
        for (int64_t i = 0; i < threads; i++) {
            jobs[i] = (struct job){f, i, count};
            if (pthread_create(&ids[i], NULL, work, &jobs[i]) != 0) return -1;
        }
        for (int64_t i = 0; i < threads; i++) {
            pthread_join(ids[i], NULL);
            sum += jobs[i].value;
        }
    }
    return sum;
}

void pass_null(void (*f)(int64_t *)) { f(NULL); }

/* 関数ポインタの NULL と、関数ポインタを置く構造体・配列。 */
typedef int64_t (*unary)(int64_t);
struct hooks { int8_t tag; unary call; unary maybe; unary table[3]; int16_t tail; };
struct small { unary call; int32_t data; };

uint64_t hooks_size(void) { return sizeof(struct hooks); }
int same_sizes(const struct hooks *h, const struct hooks *next_h, const struct small *s, const struct small *next_s) {
    return next_h == h + 1 && next_s == s + 1;
}
int64_t call_or(unary f, int64_t value) { return f ? f(value) : -1; }
int is_null(unary f) { return f == NULL; }
unary find(bool found) { return found ? twice : NULL; }

int64_t run_hooks(const struct hooks *h) {
    return h->call(1) + call_or(h->maybe, 10) + call_or(h->table[0], 100) + call_or(h->table[1], 1000) +
           call_or(h->table[2], 10000) + h->tag + h->tail;
}
void fill_hooks(struct hooks *h, bool all) {
    *h = (struct hooks){.tag = 1, .call = twice, .maybe = find(all), .table = {twice, find(all), twice}, .tail = 2};
}
int64_t run_hooks_value(struct hooks h) { return run_hooks(&h); }
struct hooks make_hooks(bool all) { struct hooks h; fill_hooks(&h, all); return h; }
int64_t run_small(struct small s, unary extra) { return s.call(s.data) + call_or(extra, 5); }
struct small make_small(unary f, int32_t data) { return (struct small){f, data}; }
unary call_of(struct small s, bool found) { return found ? s.call : NULL; }

void fill_table(unary *out, int64_t count) { for (int64_t i = 0; i < count; i++) out[i] = find(i % 2 == 0); }

#include <sys/resource.h>
/* 最大の常駐メモリ量（バイト）。 */
int64_t peak_memory(void) { struct rusage usage; getrusage(RUSAGE_SELF, &usage); return usage.ru_maxrss; }
