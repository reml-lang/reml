//! Extensions to the `std.collections` collector facade.
//!
//! The first G-2 code split covers `Table` and its CSV bridge.
//! The `Cell`, `Ref`, and `Box` witnesses stay in their own modules.

use super::map::Map;
use super::shared_audit_lane::table_load_csv_io_to_diagnostic;
use super::GuardDiagnostic;
use std::{hash::Hash, path::Path};

pub use super::table::{Table, TableCollector};

/// Converts a `Table<K, V>` to a `Map<K, V>`.
pub fn table_to_map<K, V>(table: &Table<K, V>) -> Map<K, V>
where
    K: Eq + Hash + Clone + Ord,
    V: Clone,
{
    Map::from_map(table.to_map())
}

/// Calls `Table.load_csv` according to its public contract.
pub fn table_load_csv<P>(path: P) -> Result<Table<String, String>, Box<GuardDiagnostic>>
where
    P: AsRef<Path>,
{
    Table::load_csv(path).map_err(|error| Box::new(table_load_csv_io_to_diagnostic(error)))
}

/// Calls the CSV loader with explicit header handling.
pub fn table_load_csv_with_header<P>(path: P) -> Result<Table<String, String>, Box<GuardDiagnostic>>
where
    P: AsRef<Path>,
{
    Table::load_csv_with_header(path)
        .map_err(|error| Box::new(table_load_csv_io_to_diagnostic(error)))
}
