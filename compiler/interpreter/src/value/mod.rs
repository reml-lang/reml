use super::*;

pub(crate) mod actor;
pub(crate) mod algebraic_place;
pub(crate) mod atomic;
pub(crate) mod channel;
pub(crate) mod frame;
pub(crate) mod storage;
pub(crate) mod sync;
pub(crate) mod type_bindings;

impl MirValue {
    pub(crate) fn must_move(&self) -> bool {
        match self {
            Self::Slot(_)
            | Self::Buffer(_)
            | Self::Queue(_)
            | Self::ReadView(_)
            | Self::Table(_)
            | Self::UniqueBox(_) => true,
            Self::SyncGuard(guard) => guard.is_owned(),
            Self::Closure(closure) => closure.sync_invoked.is_some(),
            Self::Constructor { args, .. }
            | Self::Tuple(args)
            | Self::Array(args)
            | Self::Set(args) => args.iter().any(Self::must_move),
            Self::Record(fields) => fields.values().any(Self::must_move),
            Self::Map(entries) => entries
                .iter()
                .any(|(key, value)| key.must_move() || value.must_move()),
            _ => false,
        }
    }

    pub(super) fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            Self::SharedString(value) => Some(value.as_str()),
            _ => None,
        }
    }

    pub fn display(&self) -> String {
        match self {
            Self::Unit => "()".into(),
            Self::Bool(value) => value.to_string(),
            Self::Int(value) => value.to_string(),
            Self::UInt(value) => value.to_string(),
            Self::Float(value) => {
                if value.is_nan() {
                    "NaN".into()
                } else {
                    value.to_string()
                }
            }
            Self::Char(value) => value.to_string(),
            Self::String(value) => value.clone(),
            Self::SharedString(value) => value.as_str().to_owned(),
            Self::ByteBuffer(value) => format!("<bytes:{}>", value.len()),
            Self::Json(value) => Json::stringify(Some(value)),
            Self::Utf8Decoder(_) => "<Utf8Decoder>".into(),
            Self::Rng(_) => "<Rng>".into(),
            Self::AudioHandle(_) => "<AudioHandle>".into(),
            Self::IoHandle(_) => "<IoHandle>".into(),
            Self::DirectoryRoot(_) => "<DirectoryRoot>".into(),
            Self::SyncResource(resource) => format!("<{}>", resource.kind()),
            Self::SyncGuard(_) => "<同期資源の取得権限>".into(),
            Self::TaskCancellation(_) => "<Cancellation>".into(),
            Self::Atomic(_) => "<Atomic>".into(),
            Self::ParseContinuation(_) => "<Continuation>".into(),
            Self::ChannelEndpoint(endpoint) => format!("<{}>", endpoint.name()),
            Self::ChannelMetricsHandle(_) => "<ChannelMetricsHandle>".into(),
            Self::ActorReply(_) => "<ReplyTo>".into(),
            Self::MovedSyncOwner => "<移動済み>".into(),
            Self::UniqueBox(_) => "<Box>".into(),
            Self::Tuple(values) => format!(
                "({})",
                values
                    .iter()
                    .map(Self::display)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Record(values) => format!(
                "{{{}}}",
                values
                    .iter()
                    .map(|(key, value)| format!("{key}: {}", value.display()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Array(values) => Self::display_sequence(values),
            Self::SumPlace(_) => "<直和型の借用>".into(),
            Self::Vector(values) => Self::display_sequence(&values.borrow()),
            Self::Ref(_) => "Ref(..)".into(),
            Self::ArrayPlace(_) => "<配列の格納先>".into(),
            Self::Slot(_) => "Slot(..)".into(),
            Self::Buffer(_) => "Buffer(..)".into(),
            Self::Queue(_) => "Queue(..)".into(),
            Self::ReadView(_) => "ReadView(..)".into(),
            Self::Map(entries) => format!(
                "Map({{{}}})",
                entries
                    .iter()
                    .map(|(key, value)| format!("{}: {}", key.display(), value.display()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Table(_) => "Table(..)".into(),
            Self::Set(values) => format!(
                "Set({{{}}})",
                values
                    .iter()
                    .map(Self::display)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Self::Iter(value) => {
                let source = match &value.source {
                    IterSource::Values(values) => values.len().to_string(),
                    IterSource::Range(_) => "range".into(),
                    IterSource::Generator(_) => "generator".into(),
                    IterSource::Unfold(state) if state.fallible => "try_unfold".into(),
                    IterSource::Unfold(_) => "unfold".into(),
                    IterSource::ScopedLines(_) => "scoped_lines".into(),
                    IterSource::ForCursor(_) => "for_cursor".into(),
                };
                format!("<iter:source={source} stages={}>", value.stages.len())
            }
            Self::Constructor { name, args } => {
                let name = name
                    .rsplit_once("::")
                    .map_or(name.as_str(), |(_, leaf)| leaf);
                if args.is_empty() {
                    name.to_string()
                } else {
                    format!(
                        "{name}({})",
                        args.iter()
                            .map(Self::display)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }
            }
            Self::Generator(_) => "<generator>".into(),
            Self::Parser(parser) => format!("<parser:{parser:?}>"),
            Self::Lexer(_) => "<lexer>".into(),
            Self::LexerOutput(output) => format!(
                "<lexer-output tokens={} complete={}>",
                output.tokens.len(),
                output.complete
            ),
            Self::Cst(tree) => format!("<cst:{}:{}>", tree.root.identity, tree.source.len()),
            Self::ParserMethod { method, .. } => format!("<parser-method:{method}>"),
            Self::Closure(value) => format!("<closure:{}:{}>", value.function, value.generation),
        }
    }

    fn display_sequence(values: &[Self]) -> String {
        let values = values
            .iter()
            .map(Self::display)
            .collect::<Vec<_>>()
            .join(", ");
        format!("[{values}]")
    }

    pub fn estimated_bytes(&self) -> u64 {
        match self {
            Self::Unit => 0,
            Self::Bool(_) | Self::Char(_) => 1,
            Self::Int(_) | Self::UInt(_) | Self::Float(_) => 16,
            Self::String(value) => value.len() as u64,
            Self::SharedString(value) => value.len() as u64,
            Self::ByteBuffer(value) => value.len() as u64,
            // 木は共有するので、値ごとには持ち手の大きさだけを数える。
            Self::Json(_) => std::mem::size_of::<SharedJson>() as u64,
            Self::Utf8Decoder(_) => std::mem::size_of::<reml_text_core::utf8::IncrementalDecoder>() as u64 + 3,
            Self::AudioHandle(_) => std::mem::size_of::<MirAudioHandle>() as u64,
            Self::IoHandle(handle) => 32 + handle.path.len() as u64,
            Self::DirectoryRoot(_) => std::mem::size_of::<MirDirectoryRoot>() as u64,
            Self::SyncResource(_) | Self::SyncGuard(_) | Self::TaskCancellation(_)
            | Self::Atomic(_)
            | Self::ChannelEndpoint(_) | Self::ChannelMetricsHandle(_) | Self::ActorReply(_)
            | Self::ParseContinuation(_) => 32,
            Self::MovedSyncOwner => 0,
            Self::UniqueBox(_) => std::mem::size_of::<Option<MirValue>>() as u64,
            Self::Tuple(values) | Self::Array(values) => {
                16 + values.iter().map(Self::estimated_bytes).sum::<u64>()
            }
            Self::Vector(values) => {
                16 + values
                    .borrow()
                    .iter()
                    .map(Self::estimated_bytes)
                    .sum::<u64>()
            }
            Self::Map(entries) => {
                24 + entries
                    .iter()
                    .map(|(key, value)| key.estimated_bytes() + value.estimated_bytes())
                    .sum::<u64>()
            }
            Self::Set(values) => 24 + values.iter().map(Self::estimated_bytes).sum::<u64>(),
            Self::Ref(_) | Self::ArrayPlace(_) | Self::SumPlace(_) | Self::Rng(_) | Self::Slot(_) | Self::ReadView(_) => 24,
            Self::Table(entries) => 24 + 48 * entries.read(Vec::len).unwrap_or(0) as u64,
            Self::Buffer(values) => 24 + 24 * values.read(Vec::len).unwrap_or(0) as u64,
            Self::Queue(_) => std::mem::size_of::<VecDeque<MirValue>>() as u64,
            Self::Iter(value) => {
                let source_bytes = match &value.source {
                    IterSource::Values(values) => values.iter().map(Self::estimated_bytes).sum(),
                    IterSource::Range(_) => {
                        std::mem::size_of::<reml_analysis_model::fixed_integer_semantics::SteppedRange>() as u64
                    }
                    IterSource::Generator(_)
                    | IterSource::Unfold(_)
                    | IterSource::ScopedLines(_)
                    | IterSource::ForCursor(_) => 16,
                };
                24 + source_bytes + value.stages.len() as u64 * 24
            }
            Self::Generator(value) => 16 + value.0.callback.estimated_bytes(),
            Self::Record(values) => {
                24 + values
                    .iter()
                    .map(|(key, value)| key.len() as u64 + value.estimated_bytes())
                    .sum::<u64>()
            }
            Self::Constructor { name, args } => {
                name.len() as u64 + args.iter().map(Self::estimated_bytes).sum::<u64>()
            }
            Self::Parser(_) | Self::ParserMethod { .. } => 16,
            Self::Lexer(_) => 128,
            Self::LexerOutput(output) => output.memory_attribution().estimated_owned_bytes,
            Self::Cst(tree) => tree.source.len() as u64 + 256,
            Self::Closure(value) => 32 + value.captures.len() as u64 * 16,
        }
    }
}
