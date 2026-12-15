//! UTF-8 value operations. The native runtime uses the same incremental decoder.
use super::super::*;
use super::ValueOperationContext;
use reml_contracts::stdlib::v3::UTF8_DECODER_MAX_BYTES;
use reml_text_core::utf8::{IncrementalDecoder, InvalidSequence, StreamError};

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    let malformed = || {
        at_expr(
            function_name,
            expr,
            "execution.mir.type_contract_missing",
            format!("{name} argument mismatch"),
        )
    };
    let result = match (name, args.as_slice()) {
        ("std.text.utf8.decode" | "std.text.utf8.decode_lossy", [value]) => {
            let bytes = mir_bytes_input(value).map_err(|()| malformed())?;
            if name == "std.text.utf8.decode_lossy" {
                MirValue::String(String::from_utf8_lossy(&bytes).into_owned())
            } else {
                match std::str::from_utf8(&bytes) {
                    Ok(text) => adt("Ok", vec![MirValue::String(text.to_owned())]),
                    Err(error) => adt(
                        "Err",
                        vec![mir_unicode_error(
                            "InvalidUtf8",
                            Some(error.valid_up_to()),
                            name,
                            Some("byte sequence is not valid UTF-8"),
                        )],
                    ),
                }
            }
        }
        ("std.text.utf8.encode", [text]) => {
            let text = text.as_str().ok_or_else(malformed)?;
            MirValue::ByteBuffer(text.as_bytes().into())
        }
        ("std.text.utf8.decoder" | "std.text.utf8.decoder_lossy", [MirValue::Record(fields)]) => {
            let allowed = 1..=UTF8_DECODER_MAX_BYTES as usize;
            let output =
                mir_usize_field(fields.get("max_output_bytes")).filter(|n| allowed.contains(n));
            let chunk =
                mir_usize_field(fields.get("max_chunk_bytes")).filter(|n| allowed.contains(n));
            let (Some(output), Some(chunk)) = (output, chunk) else {
                return Err(at_expr(
                    function_name,
                    expr,
                    "execution.program.panic",
                    "UTF-8 decoder limits must be between 1 byte and 16 MiB",
                ));
            };
            let mode = if name == "std.text.utf8.decoder_lossy" {
                InvalidSequence::Replace
            } else {
                InvalidSequence::Error
            };
            MirValue::Utf8Decoder(Rc::new(RefCell::new(IncrementalDecoder::new(
                output, chunk, mode,
            ))))
        }
        ("std.text.utf8.feed", [MirValue::Utf8Decoder(decoder), bytes]) => {
            let bytes = mir_bytes_input(bytes).map_err(|()| malformed())?;
            stream_result(decoder.borrow_mut().feed(&bytes), name)
        }
        ("std.text.utf8.finish", [MirValue::Utf8Decoder(decoder)]) => {
            stream_result(decoder.borrow_mut().finish(), name)
        }
        _ => return Err(malformed()),
    };
    context.allocate(result)
}

fn stream_result(result: Result<String, StreamError>, phase: &str) -> MirValue {
    match result {
        Ok(text) => adt("Ok", vec![MirValue::String(text)]),
        Err(error) => {
            let kind = if matches!(error, StreamError::InvalidUtf8(_)) {
                "InvalidUtf8"
            } else {
                "DecodeFailure"
            };
            adt(
                "Err",
                vec![mir_unicode_error(
                    kind,
                    error.offset(),
                    phase,
                    Some(error.message()),
                )],
            )
        }
    }
}
