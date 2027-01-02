//! Plans structural record layout conversions across ABI boundaries by matching field names and types.
//! The caller converts the actual carriers and handles retain and release operations.
use std::collections::BTreeSet;

use super::RecordField;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordLayout {
    fields: Vec<RecordField>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecordLayoutError {
    DuplicateField(String),
    InvalidIndex {
        field: String,
        expected: usize,
        actual: usize,
    },
    FieldCount {
        source: usize,
        target: usize,
    },
    MissingField(String),
    FieldType(String),
}

/// Source slot to copy into each target slot. Construction requires validated layouts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RecordLayoutConversion {
    source_indices: Vec<usize>,
}

impl RecordLayout {
    pub fn from_fields(mut fields: Vec<RecordField>) -> Result<Self, RecordLayoutError> {
        fields.sort_by_key(|field| field.layout_index);
        let mut names = BTreeSet::new();
        for (index, field) in fields.iter().enumerate() {
            if !names.insert(field.name.clone()) {
                return Err(RecordLayoutError::DuplicateField(field.name.clone()));
            }
            if field.layout_index != index {
                return Err(RecordLayoutError::InvalidIndex {
                    field: field.name.clone(),
                    expected: index,
                    actual: field.layout_index,
                });
            }
        }
        Ok(Self { fields })
    }

    pub fn fields(&self) -> &[RecordField] {
        &self.fields
    }

    /// Canonical Reml layout. Field types and expression evaluation order are preserved.
    pub fn structural(&self) -> Self {
        let mut fields = self.fields.clone();
        fields.sort_by(|left, right| left.name.cmp(&right.name));
        for (index, field) in fields.iter_mut().enumerate() {
            field.layout_index = index;
        }
        Self { fields }
    }

    /// Callers must normalize types first. Conversion requires both names and types to match.
    pub fn conversion_to(
        &self,
        target: &Self,
    ) -> Result<RecordLayoutConversion, RecordLayoutError> {
        if self.fields.len() != target.fields.len() {
            return Err(RecordLayoutError::FieldCount {
                source: self.fields.len(),
                target: target.fields.len(),
            });
        }
        let mut source_indices = Vec::with_capacity(target.fields.len());
        for field in &target.fields {
            let (index, source) = self
                .fields
                .iter()
                .enumerate()
                .find(|(_, source)| source.name == field.name)
                .ok_or_else(|| RecordLayoutError::MissingField(field.name.clone()))?;
            if source.ty != field.ty {
                return Err(RecordLayoutError::FieldType(field.name.clone()));
            }
            source_indices.push(index);
        }
        Ok(RecordLayoutConversion { source_indices })
    }
}

impl RecordLayoutConversion {
    pub fn source_indices(&self) -> &[usize] {
        &self.source_indices
    }
    pub fn is_identity(&self) -> bool {
        self.source_indices
            .iter()
            .enumerate()
            .all(|(target, source)| target == *source)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stdlib::v3::{authored_contract, SurfaceDeclaration, TypeDeclarationKind};
    use crate::stdlib::TypeExpr;

    fn field(name: &str, index: usize) -> RecordField {
        RecordField {
            name: name.into(),
            layout_index: index,
            ty: TypeExpr::named("Str", Vec::new()),
        }
    }

    #[test]
    fn all_record_contracts_roundtrip_field_types_and_slots() {
        let mut total = 0;
        let mut changed = 0;
        for surface in authored_contract().surfaces {
            let SurfaceDeclaration::Type(declaration) = surface.declaration else {
                continue;
            };
            let TypeDeclarationKind::Record { fields } = declaration.declaration else {
                continue;
            };
            let native = RecordLayout::from_fields(fields).unwrap();
            let structural = native.structural();
            let forward = native.conversion_to(&structural).unwrap();
            let backward = structural.conversion_to(&native).unwrap();
            for (slot, source) in forward.source_indices().iter().enumerate() {
                assert_eq!(
                    backward.source_indices()[*source],
                    slot,
                    "{}",
                    surface.canonical_path
                );
                assert_eq!(native.fields()[*source].ty, structural.fields()[slot].ty);
            }
            total += 1;
            changed += usize::from(!forward.is_identity());
        }
        // The native carrier for `Located<T>` matches the backend's canonical structural
        // order (span, synthetic, value), removing one conversion as of P13-018.
        // The three read-only records in P13-019 use the canonical structural layout directly.
        // The P13-020 `TokenView` adds no conversions.
        // In P13-021, two of the four public encoding records have nonidentity layouts.
        // P13-022 `MetricPoint` needs conversion to preserve the declaration order of timestamp and tags.
        // P13-024 `FfiError` needs conversion between the four public field slots and the native carrier.
        // P13-027 canonicalizes `SignalError` as a public record.
        // The socket options and `RequestOptions` of `std.net` are public records that the caller builds.
        // P13-028 makes `AuditContext` and `AuditEnvelope` canonical public records
        // and specifies how to convert them to and from the runtime carriers.
        // P13-029 synchronizes `AuditError`, `AuditPolicy`, `CompatibilityLayer`, and
        // `ConfigCompatibility` as read-only records. Three need native carrier conversions.
        // P13-030 synchronizes two config resolution types and the CLI error as read-only records.
        // P13-031 synchronizes `CapabilityError` and `CapabilityDescriptor` as read-only records.
        // N99 retires the `CliSpec` and `CliValues` records.
        // P13-032 synchronizes `PluginInvokeError`, `RuntimeBridgeDescriptor`,
        // `RuntimeBridgeHandle`, and `RuntimeBridgeAuditSpec` as records. Descriptors and handles need conversions.
        // The second P50 portable encoding group adds two JSON options types,
        // with explicit conversions between the public records and the runtime carriers.
        // The first P50 errors group adds `AvailabilityError` and `CapabilityInfo`.
        // `AvailabilityError` has an explicit public-to-runtime carrier conversion.
        // The fourth P50 system process group adds `TerminalError` and `TerminalSize`.
        // Both have explicit conversions between the public records and the runtime carriers.
        // The first P50 portable testing group adds `TestFailure`, `TestContext`,
        // `CaptureLimits`, and `CapturedStdio`. The second adds `TestReport`, `TestOptions`, and `TestSkip`.
        // The third P50 portable text group adds the two-field `DecodeLimits` record.
        // The third P50 portable text test-only group adds the public records `DocItem`,
        // `DocPage`, and `DocError`. Only `DocPage` has an identity layout.
        // RCTP-02 adds `PlanRunOptions` as a public record. The structural and
        // native carrier layouts match, so the number of nonidentity conversions stays the same.
        // CollectFailure uses the native order (error, audit).
        // `std.text.regex` adds `RegexOptions`, `RegexError`, `Match`, and `Captures`.
        // `std.gpu` adds `CommandBuffer`, `DeviceLimits`, `GpuDeviceInfo`, and `GpuError`.
        // `std.image` adds `Image` and `ImageError` in lexical order.
        // `std.gui.native` adds 18 records that native code builds in declaration order.
        // `std.audio` adds 16 records. Only `AudioLevel` is already in lexical order.
        // `std.net.http.server` adds 5 records that native code builds in declaration order.
        assert_eq!((total, changed), (174, 114));
    }

    #[test]
    fn rejects_conversion_between_same_fields_with_different_types() {
        let source = RecordLayout::from_fields(vec![field("min", 0), field("max", 1)]).unwrap();
        let mut fields = source.structural().fields().to_vec();
        fields[0].ty = TypeExpr::named("Int", Vec::new());
        let target = RecordLayout::from_fields(fields).unwrap();
        assert_eq!(
            source.conversion_to(&target),
            Err(RecordLayoutError::FieldType("max".into()))
        );
        let other = RecordLayout::from_fields(vec![field("min", 0), field("wrong", 1)]).unwrap();
        assert_eq!(
            source.conversion_to(&other),
            Err(RecordLayoutError::MissingField("wrong".into()))
        );
    }

    #[test]
    fn rejects_invalid_layouts_and_different_field_counts() {
        assert!(matches!(
            RecordLayout::from_fields(vec![field("a", 0), field("a", 1)]),
            Err(RecordLayoutError::DuplicateField(_))
        ));
        assert!(matches!(
            RecordLayout::from_fields(vec![field("a", 1)]),
            Err(RecordLayoutError::InvalidIndex { .. })
        ));
        assert!(matches!(
            RecordLayout::from_fields(vec![field("a", 0), field("b", 0)]),
            Err(RecordLayoutError::InvalidIndex { .. })
        ));
        let empty = RecordLayout::from_fields(vec![]).unwrap();
        assert!(empty.conversion_to(&empty).unwrap().is_identity());
        let one = RecordLayout::from_fields(vec![field("a", 0)]).unwrap();
        assert!(matches!(
            empty.conversion_to(&one),
            Err(RecordLayoutError::FieldCount { .. })
        ));
    }

    #[test]
    fn normalizes_field_order_by_unicode_scalar_value() {
        let source =
            RecordLayout::from_fields(vec![field("猫", 0), field("é", 1), field("a", 2)]).unwrap();
        let target = source.structural();
        assert_eq!(
            source.conversion_to(&target).unwrap().source_indices(),
            &[2, 1, 0]
        );
    }
}
