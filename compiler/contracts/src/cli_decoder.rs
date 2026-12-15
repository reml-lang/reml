//! Argument matching shared by the MIR and native implementations of std.system.cli.
use std::{collections::BTreeMap, sync::Arc};

pub struct Command<C> {
    pub name: String,
    pub about: String,
    pub decoder: Arc<Decoder<C>>,
}

pub enum Decoder<C> {
    Flag {
        name: String,
        help: String,
    },
    Option {
        name: String,
        help: String,
        callback: C,
    },
    Positional {
        name: String,
        help: String,
        callback: C,
    },
    Zip(Arc<Self>, Arc<Self>),
    Map(Arc<Self>, C),
    Commands(Vec<Command<C>>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    MissingArgument,
    UnknownFlag,
    UnknownCommand,
    ValueParseFailed,
}

#[derive(Debug)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
}

impl Error {
    fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// A validated invocation. No user decoder is called until the whole input has matched.
pub enum Invocation<'a, C> {
    Flag(bool),
    Value {
        text: &'a str,
        callback: &'a C,
    },
    Option {
        text: Option<&'a str>,
        callback: &'a C,
    },
    Pair(Box<Self>, Box<Self>),
    Map(Box<Self>, &'a C),
}

pub fn match_command<'a, C>(
    command: &'a Command<C>,
    args: &'a [String],
) -> Result<Invocation<'a, C>, Error> {
    match_decoder(&command.decoder, args)
}

fn match_decoder<'a, C>(
    decoder: &'a Decoder<C>,
    args: &'a [String],
) -> Result<Invocation<'a, C>, Error> {
    match decoder {
        Decoder::Map(inner, callback) => {
            return Ok(Invocation::Map(
                Box::new(match_decoder(inner, args)?),
                callback,
            ));
        }
        Decoder::Commands(commands) => {
            let mut by_name = BTreeMap::new();
            for command in commands {
                if command.name.is_empty()
                    || by_name.insert(command.name.as_str(), command).is_some()
                {
                    return Err(Error::new(
                        ErrorKind::ValueParseFailed,
                        format!("サブコマンド名が空か重複しています: {}", command.name),
                    ));
                }
            }
            if commands.is_empty() {
                return Err(Error::new(
                    ErrorKind::ValueParseFailed,
                    "サブコマンドが登録されていません",
                ));
            }
            let Some((first, rest)) = args.split_first() else {
                let names = commands
                    .iter()
                    .map(|command| command.name.as_str())
                    .collect::<Vec<_>>();
                return Err(Error::new(
                    ErrorKind::MissingArgument,
                    format!("サブコマンドが不足しています: {}", names.join(", ")),
                ));
            };
            let command = by_name.get(first.as_str()).ok_or_else(|| {
                Error::new(
                    ErrorKind::UnknownCommand,
                    format!("未知のサブコマンドが指定されました: {first}"),
                )
            })?;
            return match_command(command, rest);
        }
        _ => {}
    }

    let mut named = BTreeMap::new();
    let mut positional_names = Vec::new();
    collect_slots(decoder, &mut named, &mut positional_names)?;
    let positionals = read_tokens(args, &mut named, &positional_names)?;
    bind(decoder, &named, &mut positionals.into_iter())
}

enum NamedValue<'a> {
    Flag(bool),
    Option(Option<&'a str>),
}

fn collect_slots<'a, C>(
    decoder: &'a Decoder<C>,
    named: &mut BTreeMap<&'a str, NamedValue<'a>>,
    positionals: &mut Vec<&'a str>,
) -> Result<(), Error> {
    let (name, slot) = match decoder {
        Decoder::Flag { name, .. } => (name, NamedValue::Flag(false)),
        Decoder::Option { name, .. } => (name, NamedValue::Option(None)),
        Decoder::Positional { name, .. } => {
            positionals.push(name);
            return Ok(());
        }
        Decoder::Zip(left, right) => {
            collect_slots(left, named, positionals)?;
            return collect_slots(right, named, positionals);
        }
        Decoder::Map(inner, _) => return collect_slots(inner, named, positionals),
        Decoder::Commands(_) => {
            return Err(Error::new(
                ErrorKind::ValueParseFailed,
                "サブコマンドはコマンドの先頭で選択してください",
            ));
        }
    };
    if name.is_empty() || name.contains('=') || named.insert(name, slot).is_some() {
        return Err(Error::new(
            ErrorKind::ValueParseFailed,
            format!("フラグまたはオプションの名前が無効か重複しています: --{name}"),
        ));
    }
    Ok(())
}

fn read_tokens<'a>(
    args: &'a [String],
    named: &mut BTreeMap<&str, NamedValue<'a>>,
    positional_names: &[&str],
) -> Result<Vec<&'a str>, Error> {
    let mut positional_values = Vec::new();
    let mut iter = args.iter().map(String::as_str);
    let mut options = !named.is_empty() || positional_names.is_empty();
    while let Some(token) = iter.next() {
        if options && token == "--" {
            options = false;
        } else if let Some(long) = options.then(|| token.strip_prefix("--")).flatten() {
            let (name, inline) = long
                .split_once('=')
                .map_or((long, None), |(name, value)| (name, Some(value)));
            match named.get_mut(name) {
                Some(NamedValue::Flag(present)) if inline.is_none() => *present = true,
                Some(NamedValue::Option(slot)) => {
                    let value = inline.or_else(|| iter.next()).ok_or_else(|| {
                        Error::new(
                            ErrorKind::MissingArgument,
                            format!("オプション値が不足しています: --{name}"),
                        )
                    })?;
                    if slot.replace(value).is_some() {
                        return Err(Error::new(
                            ErrorKind::ValueParseFailed,
                            format!("オプションが重複しています: --{name}"),
                        ));
                    }
                }
                _ => {
                    return Err(Error::new(
                        ErrorKind::UnknownFlag,
                        format!("未知のフラグです: {token}"),
                    ))
                }
            }
        } else if options && positional_names.is_empty() && token.starts_with('-') {
            return Err(Error::new(
                ErrorKind::UnknownFlag,
                format!("未知のフラグです: {token}"),
            ));
        } else if positional_values.len() < positional_names.len() {
            positional_values.push(token);
        } else {
            let message = positional_names.last().map_or_else(
                || format!("不明な引数が指定されました: {token}"),
                |name| format!("位置引数{name}の後に余分な引数があります"),
            );
            return Err(Error::new(ErrorKind::ValueParseFailed, message));
        }
    }
    Ok(positional_values)
}

fn bind<'a, C>(
    decoder: &'a Decoder<C>,
    named: &BTreeMap<&str, NamedValue<'a>>,
    positionals: &mut impl Iterator<Item = &'a str>,
) -> Result<Invocation<'a, C>, Error> {
    match decoder {
        Decoder::Flag { name, .. } => Ok(Invocation::Flag(matches!(
            named[name.as_str()],
            NamedValue::Flag(true)
        ))),
        Decoder::Option { name, callback, .. } => {
            let NamedValue::Option(text) = named[name.as_str()] else {
                unreachable!("option slot inserted before binding");
            };
            Ok(Invocation::Option { text, callback })
        }
        Decoder::Positional { name, callback, .. } => {
            let text = positionals.next().ok_or_else(|| {
                Error::new(
                    ErrorKind::MissingArgument,
                    format!("必須引数が不足しています: {name}"),
                )
            })?;
            Ok(Invocation::Value { text, callback })
        }
        Decoder::Zip(left, right) => Ok(Invocation::Pair(
            Box::new(bind(left, named, positionals)?),
            Box::new(bind(right, named, positionals)?),
        )),
        Decoder::Map(inner, callback) => Ok(Invocation::Map(
            Box::new(bind(inner, named, positionals)?),
            callback,
        )),
        Decoder::Commands(_) => unreachable!("commands are matched before ordinary arguments"),
    }
}

pub fn render_help<C>(command: &Command<C>, width: usize) -> String {
    let mut lines = Vec::new();
    let mut syntax = Vec::new();
    describe(&command.decoder, &mut syntax, &mut lines);
    let usage = format!("Usage: {} {}", command.name, syntax.join(" "));
    std::iter::once(command.name.clone())
        .chain(std::iter::once(usage))
        .chain(std::iter::once(command.about.clone()))
        .chain(lines)
        .flat_map(|line| {
            let width = width.max(1);
            if line.chars().count() <= width {
                vec![line]
            } else {
                line.chars()
                    .collect::<Vec<_>>()
                    .chunks(width)
                    .map(|chunk| chunk.iter().collect())
                    .collect()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn describe<C>(decoder: &Decoder<C>, syntax: &mut Vec<String>, lines: &mut Vec<String>) {
    match decoder {
        Decoder::Flag { name, help } => {
            syntax.push(format!("[--{name}]"));
            lines.push(format!("  --{name}  {help}"));
        }
        Decoder::Option { name, help, .. } => {
            syntax.push(format!("[--{name} <value>]"));
            lines.push(format!("  --{name} <value>  {help}"));
        }
        Decoder::Positional { name, help, .. } => {
            syntax.push(format!("<{name}>"));
            lines.push(format!("  <{name}>  {help}"));
        }
        Decoder::Zip(left, right) => {
            describe(left, syntax, lines);
            describe(right, syntax, lines);
        }
        Decoder::Map(inner, _) => describe(inner, syntax, lines),
        Decoder::Commands(commands) => {
            let names = commands
                .iter()
                .map(|command| command.name.as_str())
                .collect::<Vec<_>>();
            syntax.push(names.join("|"));
            for command in commands {
                lines.push(format!("  {}  {}", command.name, command.about));
            }
        }
    }
}
