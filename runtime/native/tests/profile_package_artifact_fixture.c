#include <stddef.h>

extern const void *reml_profile_package_descriptor_bundle_v1(void);
extern void *reml_profile_package_fetch_cleanup_partial_v1(void *cache);
extern void *reml_profile_package_fetch_extract_v1(void *artifact, void *destination, void *limits);
extern void *reml_profile_package_fetch_fetch_v1(void *artifact, void *options);
extern void *reml_profile_package_fetch_find_offline_v1(void *cache, void *identity);
extern void *reml_profile_package_fetch_find_offline_with_evidence_v1(void *cache, void *identity, void *policy);
extern void *reml_profile_package_fetch_store_v1(void *cache, void *artifact);
extern void *reml_profile_package_fetch_store_with_evidence_v1(void *cache, void *artifact, void *evidence);
extern void *reml_profile_package_fetch_verify_v1(void *artifact, void *identity);
extern void *reml_profile_package_index_from_json_v1(void *snapshot);
extern void *reml_profile_package_lock_v1(void *resolution);
extern void *reml_profile_package_lock_from_json_v1(void *document);
extern void *reml_profile_package_lock_json_v1(void *lockfile);
extern void *reml_profile_package_read_manifest_v1(void *path);
extern void *reml_profile_package_resolve_v1(void *manifest, void *index, void *policy);
extern void *reml_profile_package_resolve_with_lock_v1(void *manifest, void *index, void *lockfile, void *policy, void *allow_downgrade);
extern void *reml_profile_package_update_v1(void *lockfile, void *request, void *index, void *policy);
extern void *reml_profile_package_validate_v1(void *manifest, void *profile, void *policy);
extern void *reml_profile_package_verify_profile_v1(void *lockfile, void *profile);
extern void *reml_profile_package_write_lockfile_v1(void *store, void *path, void *lockfile, void *options);
extern void *reml_profile_package_security_advisories_v1(void *lockfile, void *database);
extern void *reml_profile_package_security_deprecate_v1(void *authority, void *release, void *message, void *options);
extern void *reml_profile_package_security_minimum_safe_version_v1(void *package, void *requirement, void *database);
extern void *reml_profile_package_security_mutation_result_v1(void *authority, void *release, void *idempotency_key);
extern void *reml_profile_package_security_promote_v1(void *authority, void *release, void *channel, void *options);
extern void *reml_profile_package_security_restore_v1(void *authority, void *release, void *options);
extern void *reml_profile_package_security_verify_provenance_v1(void *artifact, void *policy);
extern void *reml_profile_package_security_yank_v1(void *authority, void *release, void *reason, void *options);
extern void reml_profile_package_value_release_v1(void *value);

static int release_checked(void *value, int code) {
  if (value == NULL) return code;
  reml_profile_package_value_release_v1(value);
  return 0;
}

int main(void) {
  if (reml_profile_package_descriptor_bundle_v1() == NULL) return 10;
  int status = 0;
  if ((status = release_checked(reml_profile_package_fetch_cleanup_partial_v1(NULL), 11))) return status;
  if ((status = release_checked(reml_profile_package_fetch_extract_v1(NULL, NULL, NULL), 12))) return status;
  if ((status = release_checked(reml_profile_package_fetch_fetch_v1(NULL, NULL), 13))) return status;
  if ((status = release_checked(reml_profile_package_fetch_find_offline_v1(NULL, NULL), 14))) return status;
  if ((status = release_checked(reml_profile_package_fetch_store_v1(NULL, NULL), 15))) return status;
  if ((status = release_checked(reml_profile_package_fetch_find_offline_with_evidence_v1(NULL, NULL, NULL), 35))) return status;
  if ((status = release_checked(reml_profile_package_fetch_store_with_evidence_v1(NULL, NULL, NULL), 36))) return status;
  if ((status = release_checked(reml_profile_package_fetch_verify_v1(NULL, NULL), 16))) return status;
  if (reml_profile_package_lock_v1(NULL) != NULL) return 17;
  if ((status = release_checked(reml_profile_package_read_manifest_v1(NULL), 18))) return status;
  if ((status = release_checked(reml_profile_package_resolve_v1(NULL, NULL, NULL), 19))) return status;
  if ((status = release_checked(reml_profile_package_index_from_json_v1(NULL), 31))) return status;
  if ((status = release_checked(reml_profile_package_lock_from_json_v1(NULL), 32))) return status;
  if ((status = release_checked(reml_profile_package_lock_json_v1(NULL), 33))) return status;
  if ((status = release_checked(reml_profile_package_resolve_with_lock_v1(NULL, NULL, NULL, NULL, NULL), 34))) return status;
  if ((status = release_checked(reml_profile_package_update_v1(NULL, NULL, NULL, NULL), 27))) return status;
  if ((status = release_checked(reml_profile_package_validate_v1(NULL, NULL, NULL), 28))) return status;
  if ((status = release_checked(reml_profile_package_verify_profile_v1(NULL, NULL), 29))) return status;
  if ((status = release_checked(reml_profile_package_write_lockfile_v1(NULL, NULL, NULL, NULL), 30))) return status;
  if ((status = release_checked(reml_profile_package_security_advisories_v1(NULL, NULL), 20))) return status;
  if ((status = release_checked(reml_profile_package_security_deprecate_v1(NULL, NULL, NULL, NULL), 21))) return status;
  if ((status = release_checked(reml_profile_package_security_minimum_safe_version_v1(NULL, NULL, NULL), 22))) return status;
  if ((status = release_checked(reml_profile_package_security_mutation_result_v1(NULL, NULL, NULL), 37))) return status;
  if ((status = release_checked(reml_profile_package_security_promote_v1(NULL, NULL, NULL, NULL), 23))) return status;
  if ((status = release_checked(reml_profile_package_security_restore_v1(NULL, NULL, NULL), 24))) return status;
  if ((status = release_checked(reml_profile_package_security_verify_provenance_v1(NULL, NULL), 25))) return status;
  if ((status = release_checked(reml_profile_package_security_yank_v1(NULL, NULL, NULL, NULL), 26))) return status;
  return 0;
}
