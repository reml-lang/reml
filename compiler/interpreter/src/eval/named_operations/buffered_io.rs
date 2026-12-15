//! 標準の Reader コールバックを使う行読み取り。
use super::super::*;

const MIN_CAPACITY: usize = 4096;
const MAX_LINE_BYTES: usize = 1024 * 1024;

struct LineRead {
    reader: MirValue,
    callback: Option<MirValue>,
    line: Vec<u8>,
}

impl Machine<'_> {
    pub(super) fn call_buffered_io(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match (name, args.as_slice()) {
            (
                "reml_std_io_buffered_with_reader_v1" | "reml_std_io_buffered_with_reader_v2",
                [reader, MirValue::Int(capacity), callback @ MirValue::Closure(_)],
            ) => {
                let (kind, message) = if *capacity < 0 {
                    ("InvalidInput", "buffered capacity must be nonnegative")
                } else if *capacity > MAX_LINE_BYTES as i128 {
                    ("LimitExceeded", "buffered capacity exceeds 1048576")
                } else {
                    let capacity = (*capacity).max(MIN_CAPACITY as i128);
                    return self.allocate(adt(
                        "Ok",
                        vec![adt(
                            "@BufferedReader",
                            vec![reader.clone(), MirValue::Int(capacity), callback.clone()],
                        )],
                    ));
                };
                if name == "reml_std_io_buffered_with_reader_v1" {
                    return self.allocate(mir_io_error_kind(kind, "buffered", "", message));
                }
                let cause = mir_io_error_record(kind, "buffered", None, message, adt("None", vec![]));
                let failure = MirValue::Record(BTreeMap::from([
                    ("cause".into(), cause),
                    ("reader".into(), reader.clone()),
                ]));
                self.allocate(adt("Err", vec![failure]))
            }
            ("std.io.read_line", [MirValue::Constructor { name, args }])
                if name == "@BufferedReader" =>
            {
                let [reader, MirValue::Int(capacity), callback] = args.as_slice() else {
                    return self
                        .line_error("InvalidInput", "read_line BufferedReader is malformed");
                };
                let Some(capacity) = usize::try_from(*capacity)
                    .ok()
                    .filter(|capacity| (MIN_CAPACITY..=MAX_LINE_BYTES).contains(capacity))
                else {
                    return self
                        .line_error("InvalidInput", "read_line BufferedReader is malformed");
                };
                let mut line = Vec::new();
                if line.try_reserve_exact(capacity).is_err() {
                    return self
                        .line_error("OutOfMemory", "read_line could not allocate its buffer");
                }
                let result = self.advance_line(
                    function,
                    expr.id,
                    LineRead {
                        reader: reader.clone(),
                        callback: Some(callback.clone()),
                        line,
                    },
                    None,
                );
                Self::value_from_flow(result)
            }
            _ => self.line_error("InvalidInput", "buffered I/O received invalid arguments"),
        }
    }

    pub(in crate::eval) fn read_scoped_line(
        &mut self,
        function: usize,
        expression: usize,
        reader: MirValue,
    ) -> Evaluation {
        if let Some(result) = self.read_stdin_line(&reader) {
            return result.map(Flow::Continue);
        }
        self.advance_line(
            function,
            expression,
            LineRead {
                reader,
                callback: None,
                line: Vec::new(),
            },
            None,
        )
    }

    fn advance_line(
        &mut self,
        function: usize,
        expression: usize,
        mut state: LineRead,
        mut completed: Option<(MirValue, MirStorage<Vec<MirValue>>)>,
    ) -> Evaluation {
        let expr = self.expr(function, expression)?.clone();
        loop {
            if let Some((result, buffer)) = completed.take() {
                if adt_payload(&result, "Err").is_some() {
                    return Ok(Flow::Continue(result));
                }
                if buffer.read(Vec::len) != Ok(1) {
                    return self
                        .line_error("InvalidInput", "Reader.read changed the buffer length")
                        .map(Flow::Continue);
                }
                let byte = match adt_payload(&result, "Ok") {
                    Some(Some(MirValue::Int(0))) => {
                        return if state.line.is_empty() {
                            self.allocate(adt("Ok", vec![adt("None", vec![])]))
                                .map(Flow::Continue)
                        } else {
                            self.finish_buffered_line(&state.reader, state.line)
                                .map(Flow::Continue)
                        }
                    }
                    Some(Some(MirValue::Int(1))) => buffer
                        .read(|items| match items.first() {
                            Some(MirValue::UInt(byte)) => u8::try_from(*byte).ok(),
                            _ => None,
                        })
                        .ok()
                        .flatten(),
                    _ => None,
                };
                let Some(byte) = byte else {
                    return self
                        .line_error("InvalidInput", "Reader.read returned an invalid byte count")
                        .map(Flow::Continue);
                };
                if byte == b'\n' {
                    if state.line.last() == Some(&b'\r') {
                        state.line.pop();
                    }
                    return self
                        .finish_buffered_line(&state.reader, state.line)
                        .map(Flow::Continue);
                }
                if state.line.len() == MAX_LINE_BYTES {
                    return self
                        .line_resource_error(
                            &state.reader,
                            "LimitExceeded",
                            "read_line line exceeds 1048576 bytes",
                        )
                        .map(Flow::Continue);
                }
                if state.line.try_reserve(1).is_err() {
                    return self
                        .line_error("OutOfMemory", "read_line could not grow its buffer")
                        .map(Flow::Continue);
                }
                state.line.push(byte);
            }

            let buffer = MirStorage::new(vec![MirValue::UInt(0)]);
            let outcome = if state.callback.is_none() && !Self::is_effect_io_resource(&state.reader)
            {
                self.scoped_read(&state.reader, &buffer)
            } else {
                let loan = buffer
                    .borrow_for_call(true)
                    .expect("新規バッファの書き込み借用");
                let argument = self.allocate(MirValue::Buffer(loan))?;
                let args = vec![state.reader.clone(), argument];
                if let Some(callback) = &state.callback {
                    self.invoke_callable(function, &expr, callback.clone(), args)
                } else {
                    self.call_effect_io_scope_method(function, &expr, "std.io.File.read", args)
                }
            };
            match outcome {
                Ok(value) => completed = Some((value, buffer)),
                pending => {
                    return self.after_value(pending.map(Flow::Continue), move |machine, value| {
                        machine.advance_line(function, expression, state, Some((value, buffer)))
                    });
                }
            }
        }
    }

    fn finish_buffered_line(
        &mut self,
        reader: &MirValue,
        line: Vec<u8>,
    ) -> Result<MirValue, MirDiagnostic> {
        match String::from_utf8(line) {
            Ok(line) => self.allocate(adt("Ok", vec![adt("Some", vec![MirValue::String(line)])])),
            Err(_) => {
                self.line_resource_error(reader, "InvalidInput", "read_line input is not valid UTF-8")
            }
        }
    }

    fn line_resource_error(
        &mut self,
        reader: &MirValue,
        kind: &str,
        message: &str,
    ) -> Result<MirValue, MirDiagnostic> {
        let path = ["@Reader", "@EffectReader", "@IoHandle"]
            .into_iter()
            .find_map(|carrier| mir_io_handle(reader, carrier).map(|(_, path)| path))
            .unwrap_or_default();
        self.allocate(mir_io_error_kind(kind, "read_line", &path, message))
    }

    fn line_error(&mut self, kind: &str, message: &str) -> Result<MirValue, MirDiagnostic> {
        self.allocate(mir_io_error_kind(kind, "read_line", "", message))
    }
}
