//! Typed CLI operations using the same argument matching as the native runtime.
use super::super::*;
use reml_contracts::cli_decoder::{self, Command, Decoder, ErrorKind, Invocation};

impl Machine<'_> {
    pub(in crate::eval) fn call_cli_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        operation: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let mismatch = || {
            at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.type_contract_missing",
                format!("{operation} argument mismatch"),
            )
        };
        let value = match (operation, args.as_slice()) {
            ("std.system.cli.flag", [name, help]) => {
                decoder_value("flag", [("name", name), ("help", help)])
            }
            ("std.system.cli.option" | "std.system.cli.positional", [name, help, callback]) => {
                let kind = operation
                    .strip_prefix("std.system.cli.")
                    .expect("CLI operation");
                decoder_value(
                    kind,
                    [("name", name), ("help", help), ("callback", callback)],
                )
            }
            ("std.system.cli.command", [name, about, decoder]) => adt(
                "@CliCommand",
                vec![record([
                    ("name", name),
                    ("about", about),
                    ("decoder", decoder),
                ])],
            ),
            ("std.system.cli.subcommand", [name, command]) => {
                decoder_value("subcommand", [("name", name), ("command", command)])
            }
            ("std.system.cli.subcommands", [commands]) => {
                decoder_value("subcommands", [("commands", commands)])
            }
            ("std.system.cli.zip", [left, right]) => {
                decoder_value("zip", [("left", left), ("right", right)])
            }
            ("std.system.cli.map", [decoder, callback]) => {
                decoder_value("map", [("decoder", decoder), ("callback", callback)])
            }
            ("std.system.cli.render_help", [command, width]) => {
                let command = read_command(command).ok_or_else(&mismatch)?;
                let width = match width {
                    MirValue::UInt(width) => usize::try_from(*width).unwrap_or(usize::MAX),
                    MirValue::Int(width) => usize::try_from(*width).map_err(|_| mismatch())?,
                    _ => return Err(mismatch()),
                };
                MirValue::String(cli_decoder::render_help(&command, width))
            }
            ("std.system.cli.parse", [command, MirValue::Array(args)]) => {
                let command = read_command(command).ok_or_else(&mismatch)?;
                let Some(args) = args
                    .iter()
                    .map(|value| text(value).map(str::to_owned))
                    .collect::<Option<Vec<_>>>()
                else {
                    return self.allocate(cli_error(
                        ErrorKind::ValueParseFailed,
                        "argv item is not Text",
                    ));
                };
                match cli_decoder::match_command(&command, &args) {
                    Ok(invocation) => match self.evaluate_cli(function, expr, invocation) {
                        Ok(value) => adt("Ok", vec![value]),
                        Err(CliFailure::Argument(value)) => value,
                        Err(CliFailure::Evaluation(error)) => return Err(error),
                    },
                    Err(error) => cli_error(error.kind, &error.message),
                }
            }
            _ => return Err(mismatch()),
        };
        self.allocate(value)
    }

    fn evaluate_cli(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        invocation: Invocation<'_, &MirValue>,
    ) -> Result<MirValue, CliFailure> {
        match invocation {
            Invocation::Flag(present) => Ok(MirValue::Bool(present)),
            Invocation::Option { text: None, .. } => Ok(adt("None", vec![])),
            Invocation::Option {
                text: Some(text),
                callback,
            } => {
                let value = self.decode_cli_value(function, expr, callback, text)?;
                Ok(adt("Some", vec![value]))
            }
            Invocation::Value { text, callback } => {
                self.decode_cli_value(function, expr, callback, text)
            }
            Invocation::Pair(left, right) => {
                let left = self.evaluate_cli(function, expr, *left)?;
                let right = self.evaluate_cli(function, expr, *right)?;
                Ok(MirValue::Tuple(vec![left, right]))
            }
            Invocation::Map(inner, callback) => {
                let value = self.evaluate_cli(function, expr, *inner)?;
                self.invoke_callable(function, expr, (*callback).clone(), vec![value])
                    .map_err(CliFailure::Evaluation)
            }
        }
    }

    fn decode_cli_value(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        callback: &MirValue,
        input: &str,
    ) -> Result<MirValue, CliFailure> {
        let result = self
            .invoke_callable(
                function,
                expr,
                callback.clone(),
                vec![MirValue::String(input.into())],
            )
            .map_err(CliFailure::Evaluation)?;
        if let MirValue::Constructor { name, args } = &result {
            match (name.rsplit("::").next(), args.as_slice()) {
                (Some("Ok"), [item]) => return Ok(item.clone()),
                (Some("Err"), [_]) => return Err(CliFailure::Argument(result)),
                _ => {}
            }
        }
        Err(CliFailure::Argument(cli_error(
            ErrorKind::ValueParseFailed,
            "ValueDecoder returned an invalid Result",
        )))
    }
}

enum CliFailure {
    Argument(MirValue),
    Evaluation(MirDiagnostic),
}

fn cli_error(kind: ErrorKind, message: &str) -> MirValue {
    let kind = match kind {
        ErrorKind::MissingArgument => "MissingArgument",
        ErrorKind::UnknownFlag => "UnknownFlag",
        ErrorKind::UnknownCommand => "UnknownCommand",
        ErrorKind::ValueParseFailed => "ValueParseFailed",
    };
    adt(
        "Err",
        vec![MirValue::Record(BTreeMap::from([
            ("kind".into(), adt(&format!("CliErrorKind::{kind}"), vec![])),
            ("message".into(), MirValue::String(message.into())),
            ("hint".into(), adt("None", vec![])),
        ]))],
    )
}

fn record<const N: usize>(fields: [(&str, &MirValue); N]) -> MirValue {
    MirValue::Record(
        fields
            .into_iter()
            .map(|(name, value)| (name.into(), value.clone()))
            .collect(),
    )
}

fn decoder_value<const N: usize>(kind: &str, fields: [(&str, &MirValue); N]) -> MirValue {
    let mut fields: BTreeMap<_, _> = fields
        .into_iter()
        .map(|(name, value)| (name.into(), value.clone()))
        .collect();
    fields.insert("kind".into(), MirValue::String(kind.into()));
    adt("@ArgDecoder", vec![MirValue::Record(fields)])
}

fn state<'a>(value: &'a MirValue, kind: &str) -> Option<&'a BTreeMap<String, MirValue>> {
    match value {
        MirValue::Constructor { name, args } if name == kind => match args.as_slice() {
            [MirValue::Record(fields)] => Some(fields),
            _ => None,
        },
        _ => None,
    }
}

fn text(value: &MirValue) -> Option<&str> {
    match value {
        MirValue::String(value) => Some(value),
        MirValue::SharedString(value) => Some(value.as_str()),
        _ => None,
    }
}

fn text_field(fields: &BTreeMap<String, MirValue>, name: &str) -> Option<String> {
    text(fields.get(name)?).map(str::to_owned)
}

fn read_command(value: &MirValue) -> Option<Command<&MirValue>> {
    let fields = state(value, "@CliCommand")?;
    Some(Command {
        name: text_field(fields, "name")?,
        about: text_field(fields, "about")?,
        decoder: read_decoder(fields.get("decoder")?)?,
    })
}

fn read_decoder(value: &MirValue) -> Option<Arc<Decoder<&MirValue>>> {
    let fields = state(value, "@ArgDecoder")?;
    Some(Arc::new(match text(fields.get("kind")?)? {
        "flag" => Decoder::Flag {
            name: text_field(fields, "name")?,
            help: text_field(fields, "help")?,
        },
        "option" => Decoder::Option {
            name: text_field(fields, "name")?,
            help: text_field(fields, "help")?,
            callback: fields.get("callback")?,
        },
        "positional" => Decoder::Positional {
            name: text_field(fields, "name")?,
            help: text_field(fields, "help")?,
            callback: fields.get("callback")?,
        },
        "subcommand" => {
            let mut command = read_command(fields.get("command")?)?;
            command.name = text_field(fields, "name")?;
            Decoder::Commands(vec![command])
        }
        "subcommands" => {
            let MirValue::Array(commands) = fields.get("commands")? else {
                return None;
            };
            Decoder::Commands(commands.iter().map(read_command).collect::<Option<_>>()?)
        }
        "zip" => Decoder::Zip(
            read_decoder(fields.get("left")?)?,
            read_decoder(fields.get("right")?)?,
        ),
        "map" => Decoder::Map(
            read_decoder(fields.get("decoder")?)?,
            fields.get("callback")?,
        ),
        _ => return None,
    }))
}
