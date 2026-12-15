#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

typedef struct { const uint8_t *data; int64_t length; } reml_string_t;
typedef struct {
  uint64_t magic;
  uint32_t abi_version;
  uint32_t descriptor_size;
  uint8_t package_checksum[32];
  uint64_t snapshot_witness;
} parse_descriptor_v1;

extern const parse_descriptor_v1 *reml_official_parse_descriptor_bundle_v1(void);
extern void *reml_official_parse_parser_fixture_v1(void);
extern void *reml_official_parse_document_fixture_v1(reml_string_t, uint64_t, reml_string_t);
extern void *reml_official_parse_options_fixture_v1(uint64_t, uint64_t, uint64_t, bool);
extern void *reml_official_parse_change_fixture_v1(uint64_t, uint64_t, uint64_t, reml_string_t);
extern void *reml_official_parse_singleton_change_list_v1(void *);
extern bool reml_official_parse_result_is_ok_v1(void *);
extern int32_t reml_official_parse_error_tag_v1(void *);
extern int64_t reml_official_parse_snapshot_version_v1(void *);
extern void *reml_official_parse_tooling_parse_document_v1(void *, void *, void *, const parse_descriptor_v1 *);
extern void *reml_official_parse_tooling_update_v1(void *, void *, const parse_descriptor_v1 *);
extern void *reml_official_parse_tooling_concrete_tree_v1(void *, const parse_descriptor_v1 *);
extern void *reml_official_parse_tooling_source_map_v1(void *, const parse_descriptor_v1 *);
extern void *reml_official_parse_tooling_diagnostics_v1(void *, const parse_descriptor_v1 *);
extern void *reml_adt_payload(void *);
extern void reml_official_parse_value_release_v1(void *);
extern void reml_std_parse_parser_release(void *);
extern void *reml_std_parse_string_v1(const reml_string_t *);

static reml_string_t text(const char *value) {
  reml_string_t result = {(const uint8_t *)value, (int64_t)strlen(value)};
  return result;
}

int main(void) {
  const parse_descriptor_v1 *descriptor = reml_official_parse_descriptor_bundle_v1();
  if (descriptor == NULL || descriptor->abi_version != 1 || descriptor->descriptor_size != sizeof(*descriptor)) return 10;

  void *parser = reml_official_parse_parser_fixture_v1();
  void *document = reml_official_parse_document_fixture_v1(text("fixture.reml"), 7, text("alpha + beta"));
  void *options = reml_official_parse_options_fixture_v1(128, 128, 8, false);
  if (parser == NULL || document == NULL || options == NULL) return 11;
  void *parsed = reml_official_parse_tooling_parse_document_v1(parser, document, options, descriptor);
  if (parsed == NULL || !reml_official_parse_result_is_ok_v1(parsed)) return 12;
  if (reml_official_parse_snapshot_version_v1(parsed) != 7) return 13;
  void *snapshot = reml_adt_payload(parsed);
  void *tree = reml_official_parse_tooling_concrete_tree_v1(snapshot, descriptor);
  void *map = reml_official_parse_tooling_source_map_v1(snapshot, descriptor);
  void *diagnostics = reml_official_parse_tooling_diagnostics_v1(snapshot, descriptor);
  if (tree == NULL) return 14;
  if (map == NULL) return 22;

  void *change = reml_official_parse_change_fixture_v1(7, 8, 12, text("gamma"));
  void *changes = reml_official_parse_singleton_change_list_v1(change);
  void *updated = reml_official_parse_tooling_update_v1(snapshot, changes, descriptor);
  if (updated == NULL || !reml_official_parse_result_is_ok_v1(updated)) return 15;
  if (reml_official_parse_snapshot_version_v1(updated) != 8) return 16;

  void *stale_change = reml_official_parse_change_fixture_v1(6, 0, 0, text("x"));
  void *stale_changes = reml_official_parse_singleton_change_list_v1(stale_change);
  void *stale = reml_official_parse_tooling_update_v1(snapshot, stale_changes, descriptor);
  if (stale == NULL || reml_official_parse_error_tag_v1(stale) != 2) return 17;
  if (reml_official_parse_snapshot_version_v1(parsed) != 7) return 18;

  void *utf_document = reml_official_parse_document_fixture_v1(text("utf.reml"), 1, text("\xce\xb1" "beta"));
  void *utf_parsed = reml_official_parse_tooling_parse_document_v1(parser, utf_document, options, descriptor);
  void *utf_change = reml_official_parse_change_fixture_v1(1, 1, 2, text("x"));
  void *utf_changes = reml_official_parse_singleton_change_list_v1(utf_change);
  void *utf_invalid = reml_official_parse_tooling_update_v1(reml_adt_payload(utf_parsed), utf_changes, descriptor);
  if (utf_invalid == NULL || reml_official_parse_error_tag_v1(utf_invalid) != 1) return 19;

  parse_descriptor_v1 mismatch = *descriptor;
  mismatch.magic ^= 1;
  void *descriptor_error = reml_official_parse_tooling_parse_document_v1(parser, document, options, &mismatch);
  if (descriptor_error == NULL || reml_official_parse_error_tag_v1(descriptor_error) != 5) return 20;

  void *tiny = reml_official_parse_options_fixture_v1(2, 128, 8, false);
  void *limited = reml_official_parse_tooling_parse_document_v1(parser, document, tiny, descriptor);
  if (limited == NULL || reml_official_parse_error_tag_v1(limited) != 3) return 21;

  reml_string_t exact_input = text("alpha + beta");
  void *strict_parser = reml_std_parse_string_v1(&exact_input);
  void *strict = reml_official_parse_tooling_parse_document_v1(strict_parser, document, options, descriptor);
  reml_std_parse_parser_release(strict_parser);
  if (strict == NULL || !reml_official_parse_result_is_ok_v1(strict)) return 23;
  void *parse_failed = reml_official_parse_tooling_update_v1(reml_adt_payload(strict), changes, descriptor);
  if (parse_failed == NULL || reml_official_parse_error_tag_v1(parse_failed) != 4) return 24;
  if (reml_official_parse_snapshot_version_v1(strict) != 7) return 25;

  void *owned[] = {limited, tiny, descriptor_error, utf_invalid, utf_changes, utf_change, utf_parsed,
    utf_document, stale, stale_changes, stale_change, updated, changes, change, diagnostics, map,
    tree, parsed, options, document, parse_failed, strict};
  for (size_t i = 0; i < sizeof(owned) / sizeof(owned[0]); ++i) {
    reml_official_parse_value_release_v1(owned[i]);
  }
  reml_std_parse_parser_release(parser);
  return 0;
}
