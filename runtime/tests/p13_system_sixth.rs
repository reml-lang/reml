use std::ffi::c_void;

use reml_runtime::{
    runtime::api::runtime_capabilities,
    stage::{PublicStageConversionError, StageId, StageRequirement},
};

unsafe extern "C" {
    #[link_name = "reml_std_system_runtime_capabilities"]
    fn runtime_capability_snapshot() -> *mut c_void;
    #[link_name = "reml_std_collections_set_retain_v1"]
    fn retain_set(value: *mut c_void);
    #[link_name = "reml_std_collections_set_release_v1"]
    fn release_set(value: *mut c_void);
}

#[test]
fn public_stage_requirement_tags_roundtrip_two_canonical_cases() {
    for (constructor_tag, stage_tag, expected) in [
        (0, 0, StageRequirement::Exact(StageId::Experimental)),
        (0, 1, StageRequirement::Exact(StageId::Beta)),
        (0, 2, StageRequirement::Exact(StageId::Stable)),
        (1, 0, StageRequirement::AtLeast(StageId::Experimental)),
        (1, 1, StageRequirement::AtLeast(StageId::Beta)),
        (1, 2, StageRequirement::AtLeast(StageId::Stable)),
    ] {
        let actual = StageRequirement::from_public_tags(constructor_tag, stage_tag)
            .expect("public tags must be accepted");
        assert_eq!(actual, expected);
        assert_eq!(actual.to_public_tags(), Ok((constructor_tag, stage_tag)));
    }
}

#[test]
fn public_stage_requirement_adapter_rejects_unknown_and_runtime_only_alpha() {
    assert_eq!(
        StageRequirement::from_public_tags(2, 0),
        Err(PublicStageConversionError::UnknownRequirementTag)
    );
    assert_eq!(
        StageRequirement::from_public_tags(0, 3),
        Err(PublicStageConversionError::UnknownTag)
    );
    assert_eq!(
        StageRequirement::Exact(StageId::Alpha).to_public_tags(),
        Err(PublicStageConversionError::RuntimeOnlyAlpha)
    );
    assert_eq!(
        StageRequirement::AtLeast(StageId::Alpha).to_public_tags(),
        Err(PublicStageConversionError::RuntimeOnlyAlpha)
    );
    assert_eq!(
        PublicStageConversionError::UnknownRequirementTag.code(),
        "runtime.stage.unknown_public_requirement_tag"
    );
}

#[test]
fn runtime_capability_views_are_independent_owned_snapshots() {
    let first = runtime_capabilities();
    let second = runtime_capabilities();
    assert!(!first.is_empty());
    assert_eq!(first, second);

    let mut detached_ids = first
        .iter()
        .map(|capability| capability.id.clone())
        .collect::<Vec<_>>();
    detached_ids[0].push_str(".detached");
    assert_ne!(detached_ids[0], second[0].id);
}

#[test]
fn runtime_capability_set_ffi_is_an_independent_retainable_owner() {
    let first = unsafe { runtime_capability_snapshot() };
    let second = unsafe { runtime_capability_snapshot() };
    assert!(!first.is_null());
    assert!(!second.is_null());
    assert_ne!(first, second);

    unsafe {
        retain_set(first);
        release_set(first);
        release_set(first);
        release_set(second);
    }
}
