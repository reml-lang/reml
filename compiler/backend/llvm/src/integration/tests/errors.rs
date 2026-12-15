//! Checks that MIR error transport preserves stable codes, display output, and source error types.
use crate::integration::{
    MirEffectHandlerEnvelopeError, MirExternNativeEnvelopeError, MirFunctionEnvelopeError,
    MirMetadataEnvelopeError, MirPatternEnvelopeError, MirResidualWireError, MirSnapshotError,
};
use reml_mir::{MirPilotSubsetError, MirSchemaVersion, MirSchemaVersionError};
use std::{error::Error, io};

fn transported<E: Error + 'static>(name: &str, error: E) -> serde_json::Value
where
    MirSnapshotError: From<E>,
{
    let message = error.to_string();
    let wrapped = MirSnapshotError::from(error);
    let source = wrapped.source().expect("元errorを保持");
    assert!(source.is::<E>(), "sourceの公開型identity: {name}");
    assert_eq!(source.to_string(), message);
    serde_json::json!({"name":name,"code":wrapped.code(),"message":wrapped.to_string(),"source":message})
}

#[test]
fn mir_error_transport_preserves_codes_messages_and_source_identity() {
    let mut actual = Vec::new();
    actual.push(transported(
        "io",
        io::Error::new(io::ErrorKind::NotFound, "入力が不足"),
    ));
    actual.push(transported(
        "json",
        serde_json::from_str::<serde_json::Value>("{").unwrap_err(),
    ));
    for (name, error) in [
        ("version-missing", MirSchemaVersionError::MissingVersion),
        (
            "version-format",
            MirSchemaVersionError::InvalidFormat {
                found: "不正".into(),
            },
        ),
        (
            "version-family",
            MirSchemaVersionError::UnsupportedFamily {
                found: "他のfamily".into(),
            },
        ),
        (
            "version-unsupported",
            MirSchemaVersionError::UnsupportedVersion {
                found: MirSchemaVersion { major: 0, minor: 2 },
                supported: reml_mir::CURRENT_MIR_SCHEMA_VERSION,
            },
        ),
    ] {
        actual.push(transported(name, error));
    }
    for (name, error) in [
        (
            "pilot-type",
            MirPilotSubsetError::NonPrimitiveType {
                found: "List<Int>".into(),
            },
        ),
        (
            "pilot-outside",
            MirPilotSubsetError::OutsidePilot {
                kind: "lambda".into(),
            },
        ),
        (
            "pilot-unsupported",
            MirPilotSubsetError::UnsupportedVariant {
                kind: "不明".into(),
            },
        ),
    ] {
        actual.push(transported(name, error));
    }
    for error in [
        MirFunctionEnvelopeError::CallingConvUnsupported {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::ReturnAliasUnsupported {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::ReturnTypeMissing {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::BodyMissing {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::ExprsMissing {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::BodyUnresolved {
            function: "関数/値\"\n".into(),
            body: 7,
        },
        MirFunctionEnvelopeError::ExprIdDuplicate {
            function: "関数/値\"\n".into(),
            expr_id: 7,
        },
        MirFunctionEnvelopeError::ParameterBareUnsupported {
            function: "関数/値\"\n".into(),
            index: 7,
        },
        MirFunctionEnvelopeError::ParameterNameMissing {
            function: "関数/値\"\n".into(),
            index: 7,
        },
        MirFunctionEnvelopeError::ParameterSpanMissing {
            function: "関数/値\"\n".into(),
            index: 7,
        },
        MirFunctionEnvelopeError::ParameterTypeMissing {
            function: "関数/値\"\n".into(),
            index: 7,
        },
        MirFunctionEnvelopeError::AllocationSchemaMissing {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::AllocationSchemaUnsupported {
            function: "関数/値\"\n".into(),
            schema: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::AllocationContractUnproven {
            function: "関数/値\"\n".into(),
            summary: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::AllocationBodyDigestMissing {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::AllocationBodyDigestMismatch {
            function: "関数/値\"\n".into(),
        },
        MirFunctionEnvelopeError::AllocationEvidenceSchemaUnsupported {
            function: "関数/値\"\n".into(),
            schema: "関数/値\"\n".into(),
        },
    ] {
        let name = error.code();
        actual.push(transported(name, error));
    }
    {
        let error = MirPatternEnvelopeError::new("backend.mir.pattern.kind.unknown", "関数/値\"\n");
        assert_eq!(error.code(), "backend.mir.pattern.kind.unknown");
        actual.push(transported("MirPatternEnvelopeError", error));
    }
    {
        let error = MirEffectHandlerEnvelopeError::new(
            "backend.mir.effect.resume.owner_missing",
            "関数/値\"\n",
        );
        assert_eq!(error.code(), "backend.mir.effect.resume.owner_missing");
        actual.push(transported("MirEffectHandlerEnvelopeError", error));
    }
    {
        let error = MirExternNativeEnvelopeError::new(
            "backend.mir.extern.calling_conv.invalid",
            "関数/値\"\n",
        );
        assert_eq!(error.code(), "backend.mir.extern.calling_conv.invalid");
        actual.push(transported("MirExternNativeEnvelopeError", error));
    }
    {
        let error =
            MirMetadataEnvelopeError::new("backend.mir.debug_info.schema.invalid", "関数/値\"\n");
        assert_eq!(error.code(), "backend.mir.debug_info.schema.invalid");
        actual.push(transported("MirMetadataEnvelopeError", error));
    }
    {
        let error = MirResidualWireError::new("backend.mir.binding.shape.invalid", "関数/値\"\n");
        assert_eq!(error.code(), "backend.mir.binding.shape.invalid");
        actual.push(transported("MirResidualWireError", error));
    }
    let expected: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mir_error_transport.json"
    ))
    .unwrap();
    assert_eq!(actual.len(), 31);
    assert_eq!(actual, expected);
}
