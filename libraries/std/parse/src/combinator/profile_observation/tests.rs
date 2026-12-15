//! Compares saturation, disabling, finalization, JSON, and ownership for the original observer and public State APIs.
use super::super::*;
impl ParseObserver {
    /// Creates an observer from the enable flag and output path.
    fn before_new(enabled: bool, profile_output: Option<PathBuf>) -> Self {
        Self {
            profile: ParserProfile::default(),
            enabled,
            profile_output,
        }
    }

    /// Records a packrat hit.
    fn before_record_packrat_hit(&mut self) {
        if self.enabled {
            self.profile.packrat_hits = self.profile.packrat_hits.saturating_add(1);
        }
    }

    /// Records a packrat miss.
    fn before_record_packrat_miss(&mut self) {
        if self.enabled {
            self.profile.packrat_misses = self.profile.packrat_misses.saturating_add(1);
        }
    }

    /// Records a backtrack.
    fn before_record_backtrack(&mut self) {
        if self.enabled {
            self.profile.backtracks = self.profile.backtracks.saturating_add(1);
        }
    }

    /// Records a recovery.
    fn before_record_recovery(&mut self) {
        if self.enabled {
            self.profile.recoveries = self.profile.recoveries.saturating_add(1);
        }
    }

    /// Records a left-recursion guard hit.
    fn before_record_left_recursion_guard(&mut self) {
        if self.enabled {
            self.profile.left_recursion_guard_hits =
                self.profile.left_recursion_guard_hits.saturating_add(1);
        }
    }

    /// Finalizes the collected profile.
    fn before_finalize(mut self, memo_entries: usize) -> Option<(ParserProfile, Option<PathBuf>)> {
        if !self.enabled {
            return None;
        }
        self.profile.memo_entries = memo_entries;
        Some((self.profile, self.profile_output))
    }
}
fn before_to_json(profile: &ParserProfile) -> Value {
    json!({
        "packrat_hits": profile.packrat_hits,
        "packrat_misses": profile.packrat_misses,
        "backtracks": profile.backtracks,
        "recoveries": profile.recoveries,
        "left_recursion_guard_hits": profile.left_recursion_guard_hits,
        "memo_entries": profile.memo_entries,
    })
}
impl ParseState {
    fn before_record_packrat_hit(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.before_record_packrat_hit();
        }
    }
    fn before_record_packrat_miss(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.before_record_packrat_miss();
        }
    }
    fn before_record_recovery(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.before_record_recovery();
        }
    }
    fn before_record_left_recursion_guard(&mut self) {
        if let Some(observer) = self.observer.as_mut() {
            observer.before_record_left_recursion_guard();
        }
    }
}

fn profile(mut case: usize) -> ParserProfile {
    let values = [0, 1, 17, u64::MAX - 1, u64::MAX];
    let mut next = || {
        let value = values[case % 5];
        case /= 5;
        value
    };
    ParserProfile {
        packrat_hits: next(),
        packrat_misses: next(),
        backtracks: next(),
        recoveries: next(),
        left_recursion_guard_hits: next(),
        memo_entries: 19,
    }
}
fn path(case: usize) -> Option<PathBuf> {
    match case {
        0 => None,
        1 => Some(PathBuf::new()),
        2 => Some(PathBuf::from("β/尾\0")),
        _ => Some(PathBuf::from("../profile.json")),
    }
}
fn observer(profile: ParserProfile, enabled: bool, case: usize) -> ParseObserver {
    ParseObserver {
        profile,
        enabled,
        profile_output: path(case),
    }
}
fn shown(observer: &ParseObserver) -> String {
    format!("{observer:?}")
}
#[test]
fn profile_observer_preserves_five_counters_disabled_state_saturation_json_and_path_ownership() {
    for enabled in [false, true] {
        for output in 0..4 {
            assert_eq!(
                shown(&ParseObserver::new(enabled, path(output))),
                shown(&ParseObserver::before_new(enabled, path(output)))
            );
            for case in 0..3125 {
                let mut before = observer(profile(case), enabled, output);
                let mut current = observer(profile(case), enabled, output);
                assert_eq!(current.profile.to_json(), before_to_json(&before.profile));
                for _ in 0..2 {
                    before.before_record_packrat_hit();
                    current.record_packrat_hit();
                    assert_eq!(shown(&before), shown(&current));
                    before.before_record_packrat_miss();
                    current.record_packrat_miss();
                    assert_eq!(shown(&before), shown(&current));
                    before.before_record_backtrack();
                    current.record_backtrack();
                    assert_eq!(shown(&before), shown(&current));
                    before.before_record_recovery();
                    current.record_recovery();
                    assert_eq!(shown(&before), shown(&current));
                    before.before_record_left_recursion_guard();
                    current.record_left_recursion_guard();
                    assert_eq!(shown(&before), shown(&current));
                }
                assert_eq!(current.profile.to_json(), before_to_json(&before.profile));
                for memo in [0, 19, usize::MAX] {
                    let old = before.clone();
                    let new = current.clone();
                    let pointer = new
                        .profile_output
                        .as_ref()
                        .map(|p| p.as_os_str().as_encoded_bytes().as_ptr());
                    let expected = old.before_finalize(memo);
                    let actual = new.finalize(memo);
                    assert_eq!(format!("{expected:?}"), format!("{actual:?}"));
                    if let Some((value, output)) = actual {
                        assert_eq!(value.memo_entries, memo);
                        assert_eq!(
                            output
                                .as_ref()
                                .map(|p| p.as_os_str().as_encoded_bytes().as_ptr()),
                            pointer
                        );
                        assert_eq!(value.to_json(), before_to_json(&value));
                    } else {
                        assert!(!enabled);
                    }
                }
            }
        }
    }
    let mut observer = ParseObserver::new(true, None);
    observer.record_packrat_hit();
    observer.record_packrat_hit();
    observer.record_packrat_miss();
    observer.record_backtrack();
    observer.record_recovery();
    observer.record_left_recursion_guard();
    let (profile, output) = observer.finalize(7).unwrap();
    assert!(output.is_none());
    assert_eq!(
        profile.to_json(),
        json!({"packrat_hits":2,"packrat_misses":1,"backtracks":1,"recoveries":1,"left_recursion_guard_hits":1,"memo_entries":7})
    );
    assert_eq!(
        std::any::type_name::<ParserProfile>(),
        "reml_runtime::parse::combinator::ParserProfile"
    );
    assert_eq!(
        std::any::type_name::<ParseObserver>(),
        "reml_runtime::parse::combinator::ParseObserver"
    );
}
#[test]
fn public_state_observation_delegates_four_operations_and_preserves_state_source_and_take() {
    for case in 0..625 {
        for configuration in 0..4 {
            for mode in 0..3 {
                let cfg = RunConfig {
                    packrat: configuration & 1 != 0,
                    profile: configuration & 2 != 0,
                    ..RunConfig::default()
                };
                let input = Input::new("β\n尾\0");
                let mut before = ParseState::new_with_input(input.clone(), cfg.clone());
                let mut current = ParseState::new_with_input(input.clone(), cfg);
                before.observer = if mode == 0 {
                    None
                } else {
                    Some(observer(
                        profile(case * 5 + configuration),
                        mode == 2,
                        case % 4,
                    ))
                };
                current.observer = if mode == 0 {
                    None
                } else {
                    Some(observer(
                        profile(case * 5 + configuration),
                        mode == 2,
                        case % 4,
                    ))
                };
                before.enter_dsl("検証");
                current.enter_dsl("検証");
                let error =
                    ParseError::new("先行", input.position()).with_code("observation.fixture");
                before.push_diagnostic(error.clone());
                current.push_diagnostic(error);
                for _ in 0..2 {
                    before.before_record_packrat_hit();
                    current.record_packrat_hit();
                    before.before_record_packrat_miss();
                    current.record_packrat_miss();
                    before.before_record_recovery();
                    current.record_recovery();
                    before.before_record_left_recursion_guard();
                    current.record_left_recursion_guard();
                }
                assert_eq!(format!("{before:?}"), format!("{current:?}"));
                assert!(Arc::ptr_eq(&current.input.source, &input.source));
                assert_eq!(
                    format!("{:?}", before.take_profile()),
                    format!("{:?}", current.take_profile())
                );
                assert_eq!(format!("{before:?}"), format!("{current:?}"));
                assert!(current.take_profile().is_none());
            }
        }
    }
}
