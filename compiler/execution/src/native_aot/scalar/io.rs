//! Connects typed file scopes to the shared native runtime.

use super::{FixedIntegerType, LowerError, Lowerer, Operation, ScalarType, Scope, StdApiId, Value};
use reml_mir::native_io::NativeIoMethod;

const PATH_FROM_STRING_API: StdApiId = StdApiId::from_canonical_path("std.path.from_string");
const COPY_API: StdApiId = StdApiId::from_canonical_path("std.io.stream.copy");
pub(super) const WITH_READER_API: StdApiId = StdApiId::from_canonical_path("std.io.with_reader");
pub(super) const WITH_WRITER_API: StdApiId = StdApiId::from_canonical_path("std.io.with_writer");
const PRINT_API: StdApiId = StdApiId::from_canonical_path("std.io.print");
const PRINTLN_API: StdApiId = StdApiId::from_canonical_path("std.io.println");
const EPRINTLN_API: StdApiId = StdApiId::from_canonical_path("std.io.eprintln");
const STDOUT_API: StdApiId = StdApiId::from_canonical_path("std.io.stdout");
const STDERR_API: StdApiId = StdApiId::from_canonical_path("std.io.stderr");

#[derive(Clone, Copy)]
pub(super) enum IoRuntime {
    PathFromString,
    WithReader,
    WithWriter,
    Copy,
    Print,
    Println,
    Eprintln,
    Stdout,
    Stderr,
    Direct(NativeIoMethod),
}

impl IoRuntime {
    pub(super) fn from_api(api: StdApiId) -> Option<Self> {
        match api {
            PATH_FROM_STRING_API => Some(Self::PathFromString),
            WITH_READER_API => Some(Self::WithReader),
            WITH_WRITER_API => Some(Self::WithWriter),
            COPY_API => Some(Self::Copy),
            PRINT_API => Some(Self::Print),
            PRINTLN_API => Some(Self::Println),
            EPRINTLN_API => Some(Self::Eprintln),
            STDOUT_API => Some(Self::Stdout),
            STDERR_API => Some(Self::Stderr),
            _ => None,
        }
    }

    pub(super) fn symbol(self) -> &'static str {
        match self {
            Self::PathFromString => "reml_std_path_from_string",
            Self::WithReader => "reml_io_with_reader_propagating",
            Self::WithWriter => "reml_io_with_writer_propagating",
            Self::Copy => "reml_std_io_copy",
            Self::Print => "reml_std_io_print",
            Self::Println => "reml_std_io_println",
            Self::Eprintln => "reml_std_io_eprintln",
            Self::Stdout => "reml_std_io_stdout",
            Self::Stderr => "reml_std_io_stderr",
            Self::Direct(method) => method.symbol(),
        }
    }

    fn is_print(self) -> bool {
        matches!(self, Self::Print | Self::Println | Self::Eprintln)
    }

    pub(super) fn is_stdio(self) -> bool {
        self.is_print() || matches!(self, Self::Stdout | Self::Stderr)
    }
}

impl Lowerer<'_> {
    pub(super) fn io_call(
        &mut self,
        id: usize,
        runtime: IoRuntime,
        args: &[usize],
        ty: ScalarType,
        scope: &Scope,
        depth: usize,
    ) -> Result<Value, LowerError> {
        let arity = match runtime {
            IoRuntime::PathFromString
            | IoRuntime::Print
            | IoRuntime::Println
            | IoRuntime::Eprintln => 1,
            IoRuntime::Stdout | IoRuntime::Stderr => 0,
            IoRuntime::Direct(method) => method.arity(),
            _ => 2,
        };
        if args.len() != arity {
            return Err(self.error(id, "ファイル API の引数の個数が不正です"));
        }
        let mut values = Vec::new();
        let mut types = Vec::new();
        for &argument in args {
            let (value, ty) = self.expression(argument, scope, depth)?;
            let value = if runtime.is_print() {
                self.check_type(id, ty, ScalarType::Str)?;
                self.box_field(value, ty)
            } else {
                value
            };
            values.push(self.track_temporary(value));
            types.push(ty);
        }
        match runtime {
            IoRuntime::Print | IoRuntime::Println | IoRuntime::Eprintln => {
                self.check_type(id, self.check_io_result(id, ty)?, ScalarType::Unit)?;
            }
            IoRuntime::Stdout | IoRuntime::Stderr => {
                self.check_type(id, ty, ScalarType::Writer)?;
            }
            IoRuntime::PathFromString => {
                self.check_type(id, types[0], ScalarType::Str)?;
                self.check_type(id, ty, ScalarType::Path)?;
            }
            IoRuntime::WithReader | IoRuntime::WithWriter => {
                self.check_type(id, types[0], ScalarType::Path)?;
                let resource = match runtime {
                    IoRuntime::WithReader => ScalarType::Reader,
                    _ => ScalarType::Writer,
                };
                let callable = self.callable(id, types[1])?;
                if callable.params != [resource] || callable.result != ty {
                    return Err(self.error(id, "ファイルスコープのコールバックの型が不正です"));
                }
                self.check_io_result(id, ty)?;
            }
            IoRuntime::Copy => {
                self.check_type(id, types[0], ScalarType::Reader)?;
                self.check_type(id, types[1], ScalarType::Writer)?;
                let bytes = ScalarType::Int(FixedIntegerType {
                    signed: false,
                    bits: 64,
                });
                self.check_type(id, self.check_io_result(id, ty)?, bytes)?;
            }
            IoRuntime::Direct(NativeIoMethod::ReadExact) => {
                self.check_type(id, types[0], ScalarType::Reader)?;
                self.check_type(
                    id,
                    types[1],
                    ScalarType::Int(FixedIntegerType {
                        signed: true,
                        bits: 64,
                    }),
                )?;
                self.check_type(id, self.check_io_result(id, ty)?, ScalarType::Bytes)?;
            }
            IoRuntime::Direct(NativeIoMethod::Flush) => {
                self.check_type(id, types[0], ScalarType::Writer)?;
                self.check_type(id, self.check_io_result(id, ty)?, ScalarType::Unit)?;
            }
            IoRuntime::Direct(NativeIoMethod::Write) => {
                self.check_type(id, types[0], ScalarType::Writer)?;
                self.check_type(id, types[1], ScalarType::Bytes)?;
                let count = ScalarType::Int(FixedIntegerType {
                    signed: true,
                    bits: 64,
                });
                self.check_type(id, self.check_io_result(id, ty)?, count)?;
            }
            IoRuntime::Direct(NativeIoMethod::Read | NativeIoMethod::FileRead) => {
                return Err(self.error(
                    id,
                    "ネイティブ AOT の Reader.read は Buffer<u8> に未対応です",
                ));
            }
            IoRuntime::Direct(_) => {
                return Err(self.error(
                    id,
                    "このバックエンドは File の効果ハンドラーに対応していません",
                ));
            }
        }
        let value = self.value(ty);
        let operation = Operation::IoCall(value, runtime, values.clone());
        if matches!(runtime, IoRuntime::WithReader | IoRuntime::WithWriter) {
            self.call_operation(operation)?;
        } else {
            self.push(operation);
        }
        for argument in values.into_iter().rev() {
            self.release(argument);
        }
        Ok(value)
    }

    fn check_io_result(&self, id: usize, ty: ScalarType) -> Result<ScalarType, LowerError> {
        match ty {
            ScalarType::Result(index) => {
                let [result, error] = self.module.types.results[index];
                self.check_type(id, error, ScalarType::IoError)?;
                Ok(result)
            }
            _ => Err(self.error(id, "ファイル API には Result を返す型が必要です")),
        }
    }
}
