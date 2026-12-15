use reml_runtime_ffi::prelude::{
    collectors::{
        map_from_pairs, map_keys, table_load_csv, table_to_map, vec_to_list, List, Map, Set, Table,
    },
    iter::Iter,
};

#[test]
fn list_into_iter_round_trip() {
    let list = List::from_vec(vec![1, 2, 3]);
    let collected: Vec<_> = list.into_iter().collect();
    assert_eq!(collected, vec![1, 2, 3]);
}

#[test]
fn map_into_iter_round_trip() {
    let map = Map::new()
        .insert("beta".to_string(), 2)
        .insert("alpha".to_string(), 1);
    let entries: Vec<_> = map.into_iter().collect();
    let expected = vec![("alpha".to_string(), 1), ("beta".to_string(), 2)];
    assert_eq!(entries, expected);
}

#[test]
fn set_into_iter_round_trip() {
    let set = Set::new().insert(3).insert(1).insert(2);
    let values: Vec<_> = set.into_iter().collect();
    assert_eq!(values, vec![1, 2, 3]);
}

#[test]
fn persistent_iter_stage_snapshot() {
    let values = vec![10, 20, 30];
    let iter = Iter::from_persistent("List::into_iter", values.clone());
    let stage = iter.stage_snapshot("collections.into_iter");
    assert_eq!(stage.actual, "stable");
    assert_eq!(stage.required.stage, "stable");
    assert_eq!(stage.required.mode, "exact");
    assert_eq!(stage.kind, "persistent_collection");
    assert_eq!(stage.capability, Some("iter.persistent_collection"));
    let collected: Vec<_> = iter.into_iter().collect();
    assert_eq!(collected, values);
}

#[test]
fn map_from_pairs_rejects_duplicate_key() {
    let pairs = List::from_vec(vec![("dup".to_string(), 1), ("dup".to_string(), 2)]);
    let err = map_from_pairs(pairs).expect_err("duplicate key should fail");
    assert_eq!(err.kind().as_str(), "duplicate_key");
}

#[test]
fn conversion_helpers_are_reachable_from_runtime_ffi() {
    let list = vec_to_list(reml_runtime_ffi::collections::mutable::RuntimeVec::from(
        vec![1, 2, 3],
    ));
    assert_eq!(list.to_vec(), vec![1, 2, 3]);

    let map = Map::new()
        .insert("beta".to_string(), 2)
        .insert("alpha".to_string(), 1);
    let keys = map_keys(&map).into_set().into_iter().collect::<Vec<_>>();
    assert_eq!(keys, vec!["alpha".to_string(), "beta".to_string()]);

    let mut table = Table::new();
    table.insert("b".to_string(), 2);
    table.insert("a".to_string(), 1);
    let converted = table_to_map(&table)
        .into_map()
        .into_iter()
        .collect::<Vec<_>>();
    assert_eq!(converted, vec![("a".to_string(), 1), ("b".to_string(), 2)]);
}

#[test]
fn table_load_csv_maps_io_error_to_guard_diagnostic() {
    let missing =
        std::path::PathBuf::from("/tmp/reml-core-collections-missing-table-load-csv-fixture.csv");
    let err = table_load_csv(&missing).expect_err("missing file should fail");
    assert_eq!(err.code, "collections.table.load_csv_failed");
    assert_eq!(err.domain, "runtime");
}
