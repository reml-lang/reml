//! Projects Map and Table collection results into public audit metadata.

#[derive(Clone, Copy)]
pub enum PairCollectorKind {
    Map,
    Table,
}

impl PairCollectorKind {
    fn name(self) -> &'static str {
        match self {
            Self::Map => "MapCollector",
            Self::Table => "TableCollector",
        }
    }

    pub fn success_metadata(self) -> [(&'static str, &'static str); 2] {
        let ordering = match self {
            Self::Map => "sorted_key_order",
            Self::Table => "insertion_order",
        };
        [
            ("collections.collector", self.name()),
            ("collections.ordering", ordering),
        ]
    }

    pub fn duplicate_metadata(
        self,
        conflict_key: Option<&str>,
    ) -> impl Iterator<Item = (&'static str, &str)> {
        [
            Some(("collections.collector", self.name())),
            Some(("collections.error_kind", "duplicate_key")),
            conflict_key.map(|key| ("collections.conflict_key", key)),
        ]
        .into_iter()
        .flatten()
    }
}
