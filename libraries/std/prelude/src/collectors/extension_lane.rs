//! Extensions to the `std.collections` collector facade.
//!
//! The first G-2 code split covers `Table` and its CSV bridge.
//! The `Cell`, `Ref`, and `Box` witnesses stay in their own modules.

use super::map::Map;
use super::shared_audit_lane::table_csv_diagnostic;
use super::GuardDiagnostic;
use std::hash::Hash;

pub use super::table::{Table, TableCollector};

/// Converts a `Table<K, V>` to a `Map<K, V>`.
pub fn table_to_map<K, V>(table: &Table<K, V>) -> Map<K, V>
where
    K: Eq + Hash + Clone + Ord,
    V: Clone,
{
    Map::from_map(table.to_map())
}

/// Builds a table from CSV text as `Table.from_csv` and `Table.from_csv_with_header` do.
pub fn table_from_csv(
    text: &str,
    has_header: bool,
) -> Result<Table<String, String>, Box<GuardDiagnostic>> {
    Table::from_csv(text, has_header).map_err(|error| Box::new(table_csv_diagnostic(error)))
}
