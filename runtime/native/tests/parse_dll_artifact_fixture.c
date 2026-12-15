/* Calls the public parse ABI of the actual DLL, then releases the returned owner through that same DLL. */
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <dlfcn.h>

/* Uses the existing repr(C) value ABI from ffi.rs and links no separate native helper implementation. */
typedef struct { const uint8_t *data; int64_t length; } reml_string_t;
typedef struct { void *value; void *diagnostics; } reml_parse_result_t;
typedef struct {
  uint32_t abi_version;
  int32_t status;
  void *value;
  void *diagnostics;
  size_t diagnostic_count;
} reml_parse_result_v2_t;
typedef void *(*new_parser_fn)(void);
typedef void (*parser_owner_fn)(void *);
typedef reml_parse_result_t (*run_fn)(void *, const reml_string_t *, const void *);
typedef reml_parse_result_v2_t (*run_v2_fn)(void *, const reml_string_t *, const void *);
typedef bool (*result_owner_fn)(reml_parse_result_t);

_Static_assert(sizeof(reml_parse_result_t) == 2 * sizeof(void *), "v1 値 ABI");
_Static_assert(offsetof(reml_parse_result_v2_t, value) == 8, "v2 value offset");
_Static_assert(sizeof(reml_parse_result_v2_t) == 32, "既存 64bit v2 値 ABI");

static void require(bool ok, const char *message) {
  if (!ok) { fprintf(stderr, "DLL parse consumer: %s\n", message); exit(1); }
}
static void load_symbol(void *library, const char *name, void *function, size_t size) {
  dlerror();
  void *symbol = dlsym(library, name);
  const char *error = dlerror();
  if (error) { fprintf(stderr, "%s: %s\n", name, error); exit(2); }
  require(size == sizeof(symbol) && symbol != NULL, "実 function symbol");
  memcpy(function, &symbol, size);
}
#define LOAD(variable, symbol) load_symbol(library, symbol, &variable, sizeof(variable))

int main(int argc, char **argv) {
  require(argc == 2, "DLL の絶対 path を指定");
  void *library = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
  if (!library) { fprintf(stderr, "dlopen: %s\n", dlerror()); return 2; }
  new_parser_fn eof;
  parser_owner_fn retain_parser, release_parser;
  run_fn run;
  run_v2_fn run_v2;
  result_owner_fn retain_result, release_result;
  LOAD(eof, "reml_std_parse_eof");
  LOAD(retain_parser, "reml_std_parse_parser_retain");
  LOAD(release_parser, "reml_std_parse_parser_release");
  LOAD(run, "reml_std_parse_run");
  LOAD(run_v2, "reml_std_parse_run_v2");
  LOAD(retain_result, "reml_std_parse_result_retain");
  LOAD(release_result, "reml_std_parse_result_release");
  const uint8_t empty[] = "", nonempty[] = "x", invalid[] = {0xff};
  const reml_string_t inputs[] = {{empty, 0}, {nonempty, 1}, {invalid, 1}};
  reml_parse_result_t null_result = {NULL, NULL};
  require(retain_result(null_result) && release_result(null_result), "null result の no-op");
  retain_parser(NULL);
  release_parser(NULL);
  reml_parse_result_v2_t rejected = run_v2(NULL, &inputs[0], NULL);
  require(rejected.abi_version == 2 && rejected.status == 2 &&
          rejected.value == NULL && rejected.diagnostics == NULL &&
          rejected.diagnostic_count == 0, "InvalidParser envelope");
  for (size_t round = 0; round < 1000; ++round) {
    void *parser = eof();
    require(parser != NULL, "owned EOF parser");
    retain_parser(parser);
    release_parser(parser);
    reml_parse_result_t result = run(parser, &inputs[0], NULL);
    require(result.value != NULL && result.diagnostics == NULL, "v1 EOF success");
    require(retain_result(result) && release_result(result) && release_result(result),
            "v1 result 2 owner を返却");
    reml_parse_result_v2_t success = run_v2(parser, &inputs[0], NULL);
    require(success.abi_version == 2 && success.status == 0 && success.value != NULL &&
            success.diagnostics == NULL && success.diagnostic_count == 0, "v2 EOF success");
    result = (reml_parse_result_t){success.value, success.diagnostics};
    require(release_result(result), "v2 result owner を返却");
    reml_parse_result_v2_t failure = run_v2(parser, &inputs[1], NULL);
    require(failure.abi_version == 2 && failure.status == 1 && failure.value == NULL &&
            failure.diagnostics != NULL && failure.diagnostic_count == 1, "v2 EOF failure");
    result = (reml_parse_result_t){failure.value, failure.diagnostics};
    require(retain_result(result) && release_result(result) && release_result(result),
            "diagnostic 2 owner を返却");
    rejected = run_v2(parser, &inputs[2], NULL);
    require(rejected.abi_version == 2 && rejected.status == 3 && rejected.value == NULL &&
            rejected.diagnostics == NULL && rejected.diagnostic_count == 0, "InvalidInput envelope");
    release_parser(parser);
  }
  require(dlclose(library) == 0, "全 owner 返却後に DLL を閉じる");
  puts("DLL parse consumer PASS: 1000 rounds, v1/v2 success/failure, invalid parser/input, owner/null boundaries");
  return 0;
}
