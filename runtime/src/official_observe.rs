//! Deterministic in-process conformance provider for `reml-official-observe`.
//!
//! Tests bridge lifetime, redaction, loop prevention, and bounded counter registry semantics
//! through the versioned package ABI, without an external exporter.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::Instant;

use once_cell::sync::Lazy;

const BRIDGE_MAGIC: u64 = 0x4F42_5345_5256_4252;
const HANDLE_MAGIC: u64 = 0x4F42_5345_5256_4844;
const COUNTER_MAGIC: u64 = 0x4F42_5345_5256_4354;
const HISTOGRAM_MAGIC: u64 = 0x4F42_5345_5256_4847;
const SPAN_MAGIC: u64 = 0x4F42_5345_5256_5350;
const MAX_MESSAGE_BYTES: usize = 65_536;
const MAX_ATTRIBUTES: usize = 32;
const MAX_COUNTER_NAME_BYTES: usize = 255;
const MAX_ATTRIBUTE_KEY_BYTES: usize = 128;
const MAX_ATTRIBUTE_TEXT_BYTES: usize = 4_096;
const MAX_UPDATE_BYTES: usize = 16_384;
const MAX_HISTOGRAM_BOUNDS: usize = 128;
const MAX_HEADER_ENTRIES: usize = 64;
const MAX_HEADER_NAME_BYTES: usize = 256;
const MAX_HEADER_VALUE_BYTES: usize = 4_096;
const MAX_HEADER_BYTES: usize = 32_768;
const MAX_SPAN_EVENTS: usize = 1_024;

const PROVIDER_RUNNING: u8 = 0;
const PROVIDER_DRAINING: u8 = 1;
const PROVIDER_SHUTDOWN: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BridgeError {
    InvalidOptions,
    AlreadyInstalled,
    AlreadyDetached,
    DeadlineExpired,
    LimitExceeded,
    ProviderUnavailable,
    ProviderFailure,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObserveError {
    InvalidOptions,
    LimitExceeded,
    ProviderUnavailable,
    DeadlineExpired,
    AlreadyShutdown,
    InvalidHandle,
    Internal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TraceError {
    InvalidCarrier,
    InvalidContext,
    LimitExceeded,
    ProviderShutdown,
    Internal,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MetricValue {
    Int(i64),
    Float(f64),
    Text(String),
    Bool(bool),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiagnosticLogOptions {
    pub include_notes: bool,
    pub max_message_bytes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LogTraceOptions {
    pub minimum_level: usize,
    pub max_attributes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SecurityAuditOptions {
    pub redact_all_values: bool,
    pub max_attributes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MetricOptions {
    pub description: String,
    pub unit: String,
    pub max_attributes: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HistogramOptions {
    pub description: String,
    pub unit: String,
    pub bounds: Vec<f64>,
    pub max_attributes: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TraceContext {
    pub trace_id: String,
    pub span_id: String,
    pub sampled: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct HeaderMap {
    pub entries: BTreeMap<String, String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum BridgeKind {
    DiagnosticToLog,
    LogToTrace,
    SecurityToAudit,
}

#[derive(Clone, Debug)]
#[repr(C)]
pub struct Bridge {
    magic: u64,
    kind: BridgeKind,
    max_message_bytes: usize,
    max_attributes: usize,
    redact_all_values: bool,
    installed: Arc<AtomicBool>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservedEvent {
    pub message: String,
    pub attributes: BTreeMap<String, String>,
    pub origin: Option<String>,
    pub hop: u8,
}

#[derive(Debug)]
#[repr(C)]
pub struct BridgeHandle {
    magic: u64,
    bridge: Bridge,
    live: AtomicBool,
    pending: Mutex<VecDeque<ObservedEvent>>,
}

#[derive(Debug)]
struct CounterCell {
    value: AtomicU64,
    options: MetricOptions,
}

#[derive(Clone, Debug)]
#[repr(C)]
pub struct Counter {
    magic: u64,
    name: String,
    cell: Arc<CounterCell>,
}

#[derive(Debug, Default)]
struct HistogramState {
    count: u64,
    sum: f64,
    buckets: Vec<u64>,
}

#[derive(Debug)]
struct HistogramCell {
    options: HistogramOptions,
    state: Mutex<HistogramState>,
}

#[derive(Clone, Debug)]
#[repr(C)]
pub struct Histogram {
    magic: u64,
    name: String,
    generation: u64,
    cell: Arc<HistogramCell>,
}

#[derive(Debug)]
struct SpanCell {
    // Keep opaque metadata in the provider until an exporter is added.
    #[allow(dead_code)]
    name: String,
    #[allow(dead_code)]
    attributes: BTreeMap<String, MetricValue>,
    context: TraceContext,
    generation: u64,
    live: AtomicBool,
    events: Mutex<Vec<ObservedEvent>>,
}

#[derive(Clone, Debug)]
#[repr(C)]
pub struct Span {
    magic: u64,
    cell: Arc<SpanCell>,
}

type InstrumentKey = (String, String);
type InstrumentRegistry<T> = OnceLock<Mutex<HashMap<InstrumentKey, Weak<T>>>>;

static COUNTERS: InstrumentRegistry<CounterCell> = OnceLock::new();
static HISTOGRAMS: InstrumentRegistry<HistogramCell> = OnceLock::new();
static LIVE_RESULTS: Lazy<Mutex<HashSet<usize>>> = Lazy::new(|| Mutex::new(HashSet::new()));
static PROVIDER_STATE: AtomicU8 = AtomicU8::new(PROVIDER_RUNNING);
static PROVIDER_GENERATION: AtomicU64 = AtomicU64::new(1);
static TRACE_SEQUENCE: AtomicU64 = AtomicU64::new(1);

thread_local! {
    static TRACE_STACK: RefCell<Vec<Arc<SpanCell>>> = const { RefCell::new(Vec::new()) };
}

fn counters() -> &'static Mutex<HashMap<(String, String), Weak<CounterCell>>> {
    COUNTERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn histograms() -> &'static Mutex<HashMap<(String, String), Weak<HistogramCell>>> {
    HISTOGRAMS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn provider_running() -> bool {
    PROVIDER_STATE.load(Ordering::Acquire) == PROVIDER_RUNNING
}

fn observe_running() -> Result<u64, ObserveError> {
    provider_running()
        .then(|| PROVIDER_GENERATION.load(Ordering::Acquire))
        .ok_or(ObserveError::AlreadyShutdown)
}

fn trace_running() -> Result<u64, TraceError> {
    provider_running()
        .then(|| PROVIDER_GENERATION.load(Ordering::Acquire))
        .ok_or(TraceError::ProviderShutdown)
}

pub fn diagnostic_to_log(options: DiagnosticLogOptions) -> Bridge {
    Bridge {
        magic: BRIDGE_MAGIC,
        kind: BridgeKind::DiagnosticToLog,
        max_message_bytes: options.max_message_bytes,
        max_attributes: MAX_ATTRIBUTES,
        redact_all_values: false,
        installed: Arc::new(AtomicBool::new(false)),
    }
}

pub fn log_to_trace(options: LogTraceOptions) -> Bridge {
    Bridge {
        magic: BRIDGE_MAGIC,
        kind: BridgeKind::LogToTrace,
        max_message_bytes: MAX_MESSAGE_BYTES,
        max_attributes: options.max_attributes,
        redact_all_values: false,
        installed: Arc::new(AtomicBool::new(false)),
    }
}

pub fn security_to_audit(options: SecurityAuditOptions) -> Bridge {
    Bridge {
        magic: BRIDGE_MAGIC,
        kind: BridgeKind::SecurityToAudit,
        max_message_bytes: MAX_MESSAGE_BYTES,
        max_attributes: options.max_attributes,
        redact_all_values: options.redact_all_values,
        installed: Arc::new(AtomicBool::new(false)),
    }
}

fn validate_bridge(bridge: &Bridge) -> Result<(), BridgeError> {
    if bridge.magic != BRIDGE_MAGIC
        || bridge.max_message_bytes == 0
        || bridge.max_message_bytes > MAX_MESSAGE_BYTES
        || bridge.max_attributes > MAX_ATTRIBUTES
    {
        return Err(BridgeError::InvalidOptions);
    }
    Ok(())
}

pub fn install(bridge: Bridge) -> Result<BridgeHandle, BridgeError> {
    if !provider_running() {
        return Err(BridgeError::ProviderUnavailable);
    }
    validate_bridge(&bridge)?;
    bridge
        .installed
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| BridgeError::AlreadyInstalled)?;
    Ok(BridgeHandle {
        magic: HANDLE_MAGIC,
        bridge,
        live: AtomicBool::new(true),
        pending: Mutex::new(VecDeque::new()),
    })
}

impl BridgeHandle {
    pub fn forward(&self, mut event: ObservedEvent) -> Result<bool, BridgeError> {
        if self.magic != HANDLE_MAGIC || !self.live.load(Ordering::Acquire) {
            return Err(BridgeError::AlreadyDetached);
        }
        let own_origin = match self.bridge.kind {
            BridgeKind::DiagnosticToLog => "official.observe.diagnostic_to_log",
            BridgeKind::LogToTrace => "official.observe.log_to_trace",
            BridgeKind::SecurityToAudit => "official.observe.security_to_audit",
        };
        if event.origin.as_deref() == Some(own_origin) || event.hop >= 1 {
            return Ok(false);
        }
        if event.message.len() > self.bridge.max_message_bytes
            || event.attributes.len() > self.bridge.max_attributes
        {
            return Err(BridgeError::LimitExceeded);
        }
        if self.bridge.kind == BridgeKind::SecurityToAudit {
            for (key, value) in &mut event.attributes {
                let sensitive = ["credential", "password", "secret", "token"]
                    .iter()
                    .any(|needle| key.to_ascii_lowercase().contains(needle));
                if sensitive || self.bridge.redact_all_values {
                    *value = "[redacted]".into();
                }
            }
        }
        event.origin = Some(own_origin.into());
        event.hop = event.hop.saturating_add(1);
        self.pending
            .lock()
            .map_err(|_| BridgeError::ProviderFailure)?
            .push_back(event);
        Ok(true)
    }

    pub fn pending_len(&self) -> usize {
        self.pending.lock().map(|queue| queue.len()).unwrap_or(0)
    }
}

pub fn flush(handle: &BridgeHandle, deadline: Instant) -> Result<(), BridgeError> {
    if !provider_running() {
        return Err(BridgeError::ProviderUnavailable);
    }
    if handle.magic != HANDLE_MAGIC || !handle.live.load(Ordering::Acquire) {
        return Err(BridgeError::AlreadyDetached);
    }
    if Instant::now() >= deadline {
        return Err(BridgeError::DeadlineExpired);
    }
    handle
        .pending
        .lock()
        .map_err(|_| BridgeError::ProviderFailure)?
        .clear();
    Ok(())
}

pub fn detach(handle: BridgeHandle) -> Result<(), BridgeError> {
    if handle.magic != HANDLE_MAGIC
        || handle
            .live
            .compare_exchange(true, false, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return Err(BridgeError::AlreadyDetached);
    }
    handle
        .pending
        .lock()
        .map_err(|_| BridgeError::ProviderFailure)?
        .clear();
    handle.bridge.installed.store(false, Ordering::Release);
    Ok(())
}

impl Drop for BridgeHandle {
    fn drop(&mut self) {
        if self.live.swap(false, Ordering::AcqRel) {
            self.bridge.installed.store(false, Ordering::Release);
        }
    }
}

pub fn counter(name: &str, options: MetricOptions) -> Result<Counter, BridgeError> {
    if !provider_running() {
        return Err(BridgeError::ProviderUnavailable);
    }
    if name.is_empty()
        || name.len() > MAX_COUNTER_NAME_BYTES
        || options.max_attributes > MAX_ATTRIBUTES
        || options.description.len() > MAX_ATTRIBUTE_TEXT_BYTES
        || options.unit.len() > MAX_ATTRIBUTE_KEY_BYTES
    {
        return Err(BridgeError::InvalidOptions);
    }
    let key = (name.to_owned(), options.unit.clone());
    let mut registry = counters()
        .lock()
        .map_err(|_| BridgeError::ProviderFailure)?;
    let cell = if let Some(existing) = registry.get(&key).and_then(Weak::upgrade) {
        if existing.options != options {
            return Err(BridgeError::InvalidOptions);
        }
        existing
    } else {
        let cell = Arc::new(CounterCell {
            value: AtomicU64::new(0),
            options,
        });
        registry.insert(key, Arc::downgrade(&cell));
        cell
    };
    Ok(Counter {
        magic: COUNTER_MAGIC,
        name: name.into(),
        cell,
    })
}

fn validate_attributes(
    attributes: &BTreeMap<String, MetricValue>,
    max_attributes: usize,
) -> Result<(), BridgeError> {
    if attributes.len() > max_attributes || attributes.len() > MAX_ATTRIBUTES {
        return Err(BridgeError::LimitExceeded);
    }
    let mut encoded = 0usize;
    for (key, value) in attributes {
        if key.is_empty() || key.len() > MAX_ATTRIBUTE_KEY_BYTES {
            return Err(BridgeError::LimitExceeded);
        }
        encoded = encoded
            .checked_add(key.len())
            .ok_or(BridgeError::LimitExceeded)?;
        encoded = encoded
            .checked_add(match value {
                MetricValue::Text(text) if text.len() <= MAX_ATTRIBUTE_TEXT_BYTES => text.len(),
                MetricValue::Text(_) => return Err(BridgeError::LimitExceeded),
                MetricValue::Int(_) | MetricValue::Float(_) => 8,
                MetricValue::Bool(_) => 1,
            })
            .ok_or(BridgeError::LimitExceeded)?;
    }
    if encoded > MAX_UPDATE_BYTES {
        return Err(BridgeError::LimitExceeded);
    }
    Ok(())
}

pub fn add(
    counter: &Counter,
    value: u64,
    attributes: &BTreeMap<String, MetricValue>,
) -> Result<(), BridgeError> {
    if !provider_running() || counter.magic != COUNTER_MAGIC {
        return Err(BridgeError::ProviderUnavailable);
    }
    validate_attributes(attributes, counter.cell.options.max_attributes)?;
    counter
        .cell
        .value
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            current.checked_add(value)
        })
        .map(|_| ())
        .map_err(|_| BridgeError::LimitExceeded)
}

impl Counter {
    pub fn value(&self) -> u64 {
        self.cell.value.load(Ordering::Acquire)
    }
    pub fn name(&self) -> &str {
        &self.name
    }
}

fn validate_histogram_options(name: &str, options: &HistogramOptions) -> Result<(), ObserveError> {
    if name.is_empty()
        || name.len() > MAX_COUNTER_NAME_BYTES
        || options.description.len() > MAX_ATTRIBUTE_TEXT_BYTES
        || options.unit.len() > MAX_ATTRIBUTE_KEY_BYTES
        || options.max_attributes > MAX_ATTRIBUTES
        || options.bounds.len() > MAX_HISTOGRAM_BOUNDS
        || options.bounds.iter().any(|bound| !bound.is_finite())
        || options.bounds.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err(ObserveError::InvalidOptions);
    }
    Ok(())
}

pub fn histogram(name: &str, options: HistogramOptions) -> Result<Histogram, ObserveError> {
    let generation = observe_running()?;
    validate_histogram_options(name, &options)?;
    let key = (name.to_owned(), options.unit.clone());
    let mut registry = histograms().lock().map_err(|_| ObserveError::Internal)?;
    let cell = if let Some(existing) = registry.get(&key).and_then(Weak::upgrade) {
        if existing.options != options {
            return Err(ObserveError::InvalidOptions);
        }
        existing
    } else {
        let bucket_count = options
            .bounds
            .len()
            .checked_add(1)
            .ok_or(ObserveError::LimitExceeded)?;
        let cell = Arc::new(HistogramCell {
            options,
            state: Mutex::new(HistogramState {
                buckets: vec![0; bucket_count],
                ..HistogramState::default()
            }),
        });
        registry.insert(key, Arc::downgrade(&cell));
        cell
    };
    Ok(Histogram {
        magic: HISTOGRAM_MAGIC,
        name: name.into(),
        generation,
        cell,
    })
}

pub fn record(
    histogram: &Histogram,
    value: f64,
    attributes: &BTreeMap<String, MetricValue>,
) -> Result<(), ObserveError> {
    let generation = observe_running()?;
    if histogram.magic != HISTOGRAM_MAGIC || histogram.generation != generation {
        return Err(ObserveError::InvalidHandle);
    }
    if !value.is_finite() {
        return Err(ObserveError::InvalidOptions);
    }
    validate_attributes(attributes, histogram.cell.options.max_attributes).map_err(|error| {
        match error {
            BridgeError::LimitExceeded => ObserveError::LimitExceeded,
            _ => ObserveError::InvalidOptions,
        }
    })?;
    let bucket = histogram
        .cell
        .options
        .bounds
        .partition_point(|bound| value > *bound);
    let mut state = histogram
        .cell
        .state
        .lock()
        .map_err(|_| ObserveError::Internal)?;
    let next_count = state
        .count
        .checked_add(1)
        .ok_or(ObserveError::LimitExceeded)?;
    let next_bucket = state.buckets[bucket]
        .checked_add(1)
        .ok_or(ObserveError::LimitExceeded)?;
    let next_sum = state.sum + value;
    if !next_sum.is_finite() {
        return Err(ObserveError::LimitExceeded);
    }
    state.count = next_count;
    state.buckets[bucket] = next_bucket;
    state.sum = next_sum;
    Ok(())
}

fn valid_hex_id(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && value.bytes().any(|byte| byte != b'0')
}

fn validate_trace_context(context: &TraceContext) -> Result<(), TraceError> {
    if !valid_hex_id(&context.trace_id, 32) || !valid_hex_id(&context.span_id, 16) {
        return Err(TraceError::InvalidContext);
    }
    Ok(())
}

fn validate_header_map(carrier: &HeaderMap) -> Result<(), TraceError> {
    if carrier.entries.len() > MAX_HEADER_ENTRIES {
        return Err(TraceError::LimitExceeded);
    }
    let mut total = 0usize;
    for (name, value) in &carrier.entries {
        if name.is_empty()
            || name.len() > MAX_HEADER_NAME_BYTES
            || !name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
            || value.len() > MAX_HEADER_VALUE_BYTES
        {
            return Err(TraceError::InvalidCarrier);
        }
        total = total
            .checked_add(name.len() + value.len())
            .ok_or(TraceError::LimitExceeded)?;
    }
    if total > MAX_HEADER_BYTES {
        return Err(TraceError::LimitExceeded);
    }
    Ok(())
}

pub fn extract(carrier: &HeaderMap) -> Result<TraceContext, TraceError> {
    validate_header_map(carrier)?;
    let value = carrier
        .entries
        .get("traceparent")
        .ok_or(TraceError::InvalidCarrier)?;
    let parts = value.split('-').collect::<Vec<_>>();
    if parts.len() != 4 || parts[0] != "00" || parts[3].len() != 2 {
        return Err(TraceError::InvalidCarrier);
    }
    let flags = u8::from_str_radix(parts[3], 16).map_err(|_| TraceError::InvalidCarrier)?;
    let context = TraceContext {
        trace_id: parts[1].into(),
        span_id: parts[2].into(),
        sampled: flags & 1 == 1,
    };
    validate_trace_context(&context).map_err(|_| TraceError::InvalidCarrier)?;
    Ok(context)
}

pub fn inject(context: &TraceContext, carrier: &mut HeaderMap) -> Result<(), TraceError> {
    validate_trace_context(context)?;
    validate_header_map(carrier)?;
    let mut next = carrier.clone();
    next.entries.insert(
        "traceparent".into(),
        format!(
            "00-{}-{}-{:02x}",
            context.trace_id,
            context.span_id,
            u8::from(context.sampled)
        ),
    );
    validate_header_map(&next)?;
    *carrier = next;
    Ok(())
}

pub fn context() -> Result<TraceContext, TraceError> {
    trace_running()?;
    TRACE_STACK.with(|stack| {
        stack
            .borrow()
            .last()
            .map(|span| span.context.clone())
            .ok_or(TraceError::InvalidContext)
    })
}

fn next_trace_sequence() -> Result<u64, TraceError> {
    TRACE_SEQUENCE
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            current.checked_add(1)
        })
        .map_err(|_| TraceError::Internal)
}

pub fn span(name: &str, attributes: &BTreeMap<String, MetricValue>) -> Result<Span, TraceError> {
    let generation = trace_running()?;
    if name.is_empty() || name.len() > MAX_COUNTER_NAME_BYTES {
        return Err(TraceError::InvalidContext);
    }
    validate_attributes(attributes, MAX_ATTRIBUTES).map_err(|error| match error {
        BridgeError::LimitExceeded => TraceError::LimitExceeded,
        _ => TraceError::InvalidContext,
    })?;
    let parent = TRACE_STACK.with(|stack| stack.borrow().last().cloned());
    let sequence = next_trace_sequence()?;
    let context = if let Some(parent) = parent {
        if parent.generation != generation || !parent.live.load(Ordering::Acquire) {
            return Err(TraceError::InvalidContext);
        }
        TraceContext {
            trace_id: parent.context.trace_id.clone(),
            span_id: format!("{sequence:016x}"),
            sampled: parent.context.sampled,
        }
    } else {
        TraceContext {
            trace_id: format!("{generation:016x}{sequence:016x}"),
            span_id: format!("{sequence:016x}"),
            sampled: true,
        }
    };
    Ok(Span {
        magic: SPAN_MAGIC,
        cell: Arc::new(SpanCell {
            name: name.into(),
            attributes: attributes.clone(),
            context,
            generation,
            live: AtomicBool::new(true),
            events: Mutex::new(Vec::new()),
        }),
    })
}

pub fn event(
    span: &Span,
    name: &str,
    attributes: &BTreeMap<String, MetricValue>,
) -> Result<(), TraceError> {
    let generation = trace_running()?;
    if span.magic != SPAN_MAGIC
        || span.cell.generation != generation
        || !span.cell.live.load(Ordering::Acquire)
    {
        return Err(TraceError::InvalidContext);
    }
    if name.is_empty() || name.len() > MAX_COUNTER_NAME_BYTES {
        return Err(TraceError::InvalidContext);
    }
    validate_attributes(attributes, MAX_ATTRIBUTES).map_err(|error| match error {
        BridgeError::LimitExceeded => TraceError::LimitExceeded,
        _ => TraceError::InvalidContext,
    })?;
    let mut events = span.cell.events.lock().map_err(|_| TraceError::Internal)?;
    if events.len() >= MAX_SPAN_EVENTS {
        return Err(TraceError::LimitExceeded);
    }
    events.push(ObservedEvent {
        message: name.into(),
        attributes: attributes
            .iter()
            .map(|(key, value)| (key.clone(), format!("{value:?}")))
            .collect(),
        origin: Some("official.observe.trace.event".into()),
        hop: 0,
    });
    Ok(())
}

struct TraceScopeGuard;

impl Drop for TraceScopeGuard {
    fn drop(&mut self) {
        TRACE_STACK.with(|stack| {
            stack.borrow_mut().pop();
        });
    }
}

pub fn in_span<T, E>(span: &Span, run: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let generation = trace_running().expect("validated official.observe Span provider state");
    assert!(
        span.magic == SPAN_MAGIC
            && span.cell.generation == generation
            && span.cell.live.load(Ordering::Acquire),
        "invalid official.observe Span"
    );
    TRACE_STACK.with(|stack| stack.borrow_mut().push(span.cell.clone()));
    let _guard = TraceScopeGuard;
    run()
}

pub fn shutdown(deadline: Instant) -> Result<(), ObserveError> {
    if Instant::now() >= deadline {
        return Err(ObserveError::DeadlineExpired);
    }
    shutdown_ready()
}

fn shutdown_ready() -> Result<(), ObserveError> {
    PROVIDER_STATE
        .compare_exchange(
            PROVIDER_RUNNING,
            PROVIDER_DRAINING,
            Ordering::AcqRel,
            Ordering::Acquire,
        )
        .map_err(|state| {
            if state == PROVIDER_SHUTDOWN {
                ObserveError::AlreadyShutdown
            } else {
                ObserveError::ProviderUnavailable
            }
        })?;
    let mut counters = match counters().lock() {
        Ok(counters) => counters,
        Err(_) => {
            PROVIDER_STATE.store(PROVIDER_RUNNING, Ordering::Release);
            return Err(ObserveError::Internal);
        }
    };
    let mut histograms = match histograms().lock() {
        Ok(histograms) => histograms,
        Err(_) => {
            PROVIDER_STATE.store(PROVIDER_RUNNING, Ordering::Release);
            return Err(ObserveError::Internal);
        }
    };
    counters.clear();
    histograms.clear();
    PROVIDER_GENERATION.fetch_add(1, Ordering::AcqRel);
    PROVIDER_STATE.store(PROVIDER_SHUTDOWN, Ordering::Release);
    Ok(())
}

#[cfg(test)]
fn test_span(context: TraceContext) -> Span {
    Span {
        magic: SPAN_MAGIC,
        cell: Arc::new(SpanCell {
            name: "test".into(),
            attributes: BTreeMap::new(),
            context,
            generation: PROVIDER_GENERATION.load(Ordering::Acquire),
            live: AtomicBool::new(true),
            events: Mutex::new(Vec::new()),
        }),
    }
}

extern "C" fn release_bridge(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut Bridge) });
    }
}
extern "C" fn release_handle(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut BridgeHandle) });
    }
}
extern "C" fn release_counter(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut Counter) });
    }
}
extern "C" fn release_histogram(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut Histogram) });
    }
}
extern "C" fn release_span(payload: *mut c_void) {
    if !payload.is_null() {
        drop(unsafe { Box::from_raw(payload as *mut Span) });
    }
}
fn owner<T>(value: T, release: extern "C" fn(*mut c_void)) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast();
    unsafe { crate::reml_foreign_owner_new(payload, release as *mut c_void) }
}
fn track(value: *mut c_void) -> *mut c_void {
    if !value.is_null() {
        LIVE_RESULTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(value as usize);
    }
    value
}
unsafe fn payload<T>(value: *mut c_void, magic: u64) -> Option<&'static T> {
    if value.is_null()
        || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_FOREIGN_OWNER
    {
        return None;
    }
    let payload = unsafe { crate::reml_foreign_owner_payload(value) } as *const T;
    if payload.is_null() || unsafe { *(payload as *const u64) } != magic {
        return None;
    }
    Some(unsafe { &*payload })
}
fn error_tag(error: BridgeError) -> i32 {
    match error {
        BridgeError::InvalidOptions => 0,
        BridgeError::AlreadyInstalled => 1,
        BridgeError::AlreadyDetached => 2,
        BridgeError::DeadlineExpired => 3,
        BridgeError::LimitExceeded => 4,
        BridgeError::ProviderUnavailable => 5,
        BridgeError::ProviderFailure => 6,
    }
}
fn observe_error_tag(error: ObserveError) -> i32 {
    match error {
        ObserveError::InvalidOptions => 0,
        ObserveError::LimitExceeded => 1,
        ObserveError::ProviderUnavailable => 2,
        ObserveError::DeadlineExpired => 3,
        ObserveError::AlreadyShutdown => 4,
        ObserveError::InvalidHandle => 5,
        ObserveError::Internal => 6,
    }
}
fn trace_error_tag(error: TraceError) -> i32 {
    match error {
        TraceError::InvalidCarrier => 0,
        TraceError::InvalidContext => 1,
        TraceError::LimitExceeded => 2,
        TraceError::ProviderShutdown => 3,
        TraceError::Internal => 4,
    }
}
unsafe fn error_result(error: BridgeError) -> *mut c_void {
    let value = unsafe { crate::reml_adt_new(error_tag(error), std::ptr::null_mut()) };
    unsafe { crate::reml_result_err_payload(value) }
}
unsafe fn observe_error_result(error: ObserveError) -> *mut c_void {
    let value = unsafe { crate::reml_adt_new(observe_error_tag(error), std::ptr::null_mut()) };
    unsafe { crate::reml_result_err_payload(value) }
}
unsafe fn trace_error_result(error: TraceError) -> *mut c_void {
    let value = unsafe { crate::reml_adt_new(trace_error_tag(error), std::ptr::null_mut()) };
    unsafe { crate::reml_result_err_payload(value) }
}
unsafe fn ok_unit() -> *mut c_void {
    unsafe { crate::reml_result_ok_payload(std::ptr::null_mut()) }
}
unsafe fn uint_field(record: *mut c_void, index: usize) -> Option<usize> {
    let value = crate::net_field_ptr(record, index);
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_INT {
        return None;
    }
    usize::try_from(unsafe { crate::reml_unbox_i64(value) }).ok()
}
unsafe fn bool_field(record: *mut c_void, index: usize) -> Option<bool> {
    let value = crate::net_field_ptr(record, index);
    if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_BOOL {
        return None;
    }
    Some(unsafe { crate::reml_unbox_bool(value) })
}
#[export_name = "reml_official_observe_bridge_diagnostic_to_log_v1"]
pub extern "C" fn bridge_diagnostic_to_log_v1(options: *mut c_void) -> *mut c_void {
    let options = unsafe {
        DiagnosticLogOptions {
            include_notes: bool_field(options, 0).unwrap_or(false),
            max_message_bytes: uint_field(options, 1).unwrap_or(0),
        }
    };
    track(owner(diagnostic_to_log(options), release_bridge))
}
#[export_name = "reml_official_observe_bridge_log_to_trace_v1"]
pub extern "C" fn bridge_log_to_trace_v1(options: *mut c_void) -> *mut c_void {
    let options = unsafe {
        LogTraceOptions {
            minimum_level: uint_field(options, 0).unwrap_or(0),
            max_attributes: uint_field(options, 1).unwrap_or(MAX_ATTRIBUTES + 1),
        }
    };
    track(owner(log_to_trace(options), release_bridge))
}
#[export_name = "reml_official_observe_bridge_security_to_audit_v1"]
pub extern "C" fn bridge_security_to_audit_v1(options: *mut c_void) -> *mut c_void {
    let options = unsafe {
        SecurityAuditOptions {
            redact_all_values: bool_field(options, 0).unwrap_or(true),
            max_attributes: uint_field(options, 1).unwrap_or(MAX_ATTRIBUTES + 1),
        }
    };
    track(owner(security_to_audit(options), release_bridge))
}
#[export_name = "reml_official_observe_bridge_install_v1"]
pub extern "C" fn bridge_install_v1(bridge: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(bridge) = payload::<Bridge>(bridge, BRIDGE_MAGIC).cloned() else {
                return error_result(BridgeError::ProviderUnavailable);
            };
            match install(bridge) {
                Ok(handle) => crate::reml_result_ok_payload(owner(handle, release_handle)),
                Err(error) => error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { error_result(BridgeError::ProviderFailure) }),
    )
}
#[export_name = "reml_official_observe_bridge_flush_v1"]
pub extern "C" fn bridge_flush_v1(handle: *mut c_void, deadline: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(handle) = payload::<BridgeHandle>(handle, HANDLE_MAGIC) else {
                return error_result(BridgeError::AlreadyDetached);
            };
            if deadline.is_null() {
                return error_result(BridgeError::InvalidOptions);
            }
            match crate::p50_deadline_gate(deadline) {
                crate::P50DeadlineGate::Open => {}
                crate::P50DeadlineGate::Expired => {
                    return error_result(BridgeError::DeadlineExpired)
                }
                crate::P50DeadlineGate::Invalid => {
                    return error_result(BridgeError::InvalidOptions)
                }
            }
            handle
                .pending
                .lock()
                .map_err(|_| BridgeError::ProviderFailure)
                .map(|mut queue| queue.clear())
                .map(|_| ok_unit())
                .unwrap_or_else(|error| error_result(error))
        }))
        .unwrap_or_else(|_| unsafe { error_result(BridgeError::ProviderFailure) }),
    )
}
#[export_name = "reml_official_observe_bridge_detach_v1"]
pub extern "C" fn bridge_detach_v1(handle: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(handle) = payload::<BridgeHandle>(handle, HANDLE_MAGIC) else {
                return error_result(BridgeError::AlreadyDetached);
            };
            if handle.live.swap(false, Ordering::AcqRel) {
                handle.bridge.installed.store(false, Ordering::Release);
                handle
                    .pending
                    .lock()
                    .map(|mut queue| queue.clear())
                    .map(|_| ok_unit())
                    .unwrap_or_else(|_| error_result(BridgeError::ProviderFailure))
            } else {
                error_result(BridgeError::AlreadyDetached)
            }
        }))
        .unwrap_or_else(|_| unsafe { error_result(BridgeError::ProviderFailure) }),
    )
}

unsafe fn metric_options(value: *mut c_void) -> Option<MetricOptions> {
    Some(MetricOptions {
        description: unsafe { crate::net_string_from_value(crate::net_field_ptr(value, 0)) }?,
        unit: unsafe { crate::net_string_from_value(crate::net_field_ptr(value, 1)) }?,
        max_attributes: unsafe { uint_field(value, 2) }?,
    })
}
unsafe fn metric_attributes(
    value: *mut c_void,
) -> Result<BTreeMap<String, MetricValue>, BridgeError> {
    let entries =
        unsafe { crate::runtime_map_entries(value) }.ok_or(BridgeError::InvalidOptions)?;
    let mut result = BTreeMap::new();
    for (key, value) in entries {
        let key =
            unsafe { crate::net_string_from_value(key) }.ok_or(BridgeError::InvalidOptions)?;
        if value.is_null() || unsafe { crate::reml_get_type_tag(value) } != crate::REML_TAG_ADT {
            return Err(BridgeError::InvalidOptions);
        }
        let payload = unsafe { crate::reml_adt_payload(value) };
        let metric = if unsafe { crate::reml_is_ctor_tag(value, 0) } {
            if payload.is_null()
                || unsafe { crate::reml_get_type_tag(payload) } != crate::REML_TAG_INT
            {
                return Err(BridgeError::InvalidOptions);
            }
            MetricValue::Int(unsafe { crate::reml_unbox_i64(payload) })
        } else if unsafe { crate::reml_is_ctor_tag(value, 1) } {
            if payload.is_null()
                || unsafe { crate::reml_get_type_tag(payload) } != crate::REML_TAG_FLOAT
            {
                return Err(BridgeError::InvalidOptions);
            }
            MetricValue::Float(unsafe { crate::reml_unbox_float(payload) })
        } else if unsafe { crate::reml_is_ctor_tag(value, 2) } {
            MetricValue::Text(
                unsafe { crate::net_string_from_value(payload) }
                    .ok_or(BridgeError::InvalidOptions)?,
            )
        } else if unsafe { crate::reml_is_ctor_tag(value, 3) } {
            if payload.is_null()
                || unsafe { crate::reml_get_type_tag(payload) } != crate::REML_TAG_BOOL
            {
                return Err(BridgeError::InvalidOptions);
            }
            MetricValue::Bool(unsafe { crate::reml_unbox_bool(payload) })
        } else {
            return Err(BridgeError::InvalidOptions);
        };
        result.insert(key, metric);
    }
    Ok(result)
}

unsafe fn histogram_options(value: *mut c_void) -> Option<HistogramOptions> {
    let bounds = unsafe {
        crate::runtime_collect_ptr_list(crate::net_field_ptr(value, 2))
            .into_iter()
            .map(|bound| {
                (!bound.is_null() && crate::reml_get_type_tag(bound) == crate::REML_TAG_FLOAT)
                    .then(|| crate::reml_unbox_float(bound))
            })
            .collect::<Option<Vec<_>>>()?
    };
    Some(HistogramOptions {
        description: unsafe { crate::net_string_from_value(crate::net_field_ptr(value, 0)) }?,
        unit: unsafe { crate::net_string_from_value(crate::net_field_ptr(value, 1)) }?,
        bounds,
        max_attributes: unsafe { uint_field(value, 3) }?,
    })
}

unsafe fn trace_context_from_value(value: *mut c_void) -> Option<TraceContext> {
    Some(TraceContext {
        trace_id: unsafe { crate::net_string_from_value(crate::net_field_ptr(value, 0)) }?,
        span_id: unsafe { crate::net_string_from_value(crate::net_field_ptr(value, 1)) }?,
        sampled: unsafe { bool_field(value, 2) }?,
    })
}

unsafe fn trace_context_value(context: &TraceContext) -> *mut c_void {
    unsafe {
        crate::runtime_owned_record(vec![
            crate::runtime_box_string(&context.trace_id),
            crate::runtime_box_string(&context.span_id),
            crate::reml_box_bool(u8::from(context.sampled)),
        ])
    }
}

unsafe fn header_map_from_value(value: *mut c_void) -> Option<HeaderMap> {
    let entries = unsafe { crate::runtime_map_entries(crate::net_field_ptr(value, 0)) }?;
    let mut result = BTreeMap::new();
    for (name, value) in entries {
        result.insert(unsafe { crate::net_string_from_value(name) }?, unsafe {
            crate::net_string_from_value(value)
        }?);
    }
    Some(HeaderMap { entries: result })
}

unsafe fn header_entries_value(entries: &BTreeMap<String, String>) -> *mut c_void {
    let mut map = unsafe { crate::Map_u002Eempty_map() };
    for (name, value) in entries {
        map = unsafe {
            crate::runtime_map_insert_owned_local(
                map,
                crate::runtime_box_string(name),
                crate::runtime_box_string(value),
            )
        };
    }
    map
}
#[export_name = "reml_official_observe_metric_counter_v1"]
pub extern "C" fn metric_counter_v1(name: *mut c_void, options: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(name) = crate::net_string_from_value(name) else {
                return error_result(BridgeError::InvalidOptions);
            };
            let Some(options) = metric_options(options) else {
                return error_result(BridgeError::InvalidOptions);
            };
            match counter(&name, options) {
                Ok(counter) => crate::reml_result_ok_payload(owner(counter, release_counter)),
                Err(error) => error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { error_result(BridgeError::ProviderFailure) }),
    )
}
#[export_name = "reml_official_observe_metric_add_v1"]
pub extern "C" fn metric_add_v1(
    counter_value: *mut c_void,
    value: *mut c_void,
    attributes: *mut c_void,
) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(counter) = payload::<Counter>(counter_value, COUNTER_MAGIC) else {
                return error_result(BridgeError::ProviderUnavailable);
            };
            if value.is_null() || crate::reml_get_type_tag(value) != crate::REML_TAG_INT {
                return error_result(BridgeError::InvalidOptions);
            }
            let Ok(value) = u64::try_from(crate::reml_unbox_i64(value)) else {
                return error_result(BridgeError::InvalidOptions);
            };
            let attributes = match metric_attributes(attributes) {
                Ok(attributes) => attributes,
                Err(error) => return error_result(error),
            };
            match add(counter, value, &attributes) {
                Ok(()) => ok_unit(),
                Err(error) => error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { error_result(BridgeError::ProviderFailure) }),
    )
}

#[export_name = "reml_official_observe_metric_histogram_v1"]
pub extern "C" fn metric_histogram_v1(name: *mut c_void, options: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(name) = crate::net_string_from_value(name) else {
                return observe_error_result(ObserveError::InvalidOptions);
            };
            let Some(options) = histogram_options(options) else {
                return observe_error_result(ObserveError::InvalidOptions);
            };
            match histogram(&name, options) {
                Ok(histogram) => crate::reml_result_ok_payload(owner(histogram, release_histogram)),
                Err(error) => observe_error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { observe_error_result(ObserveError::Internal) }),
    )
}

#[export_name = "reml_official_observe_metric_record_v1"]
pub extern "C" fn metric_record_v1(
    histogram_value: *mut c_void,
    value: *mut c_void,
    attributes: *mut c_void,
) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(histogram) = payload::<Histogram>(histogram_value, HISTOGRAM_MAGIC) else {
                return observe_error_result(ObserveError::InvalidHandle);
            };
            if value.is_null() || crate::reml_get_type_tag(value) != crate::REML_TAG_FLOAT {
                return observe_error_result(ObserveError::InvalidOptions);
            }
            let attributes = match metric_attributes(attributes) {
                Ok(attributes) => attributes,
                Err(BridgeError::LimitExceeded) => {
                    return observe_error_result(ObserveError::LimitExceeded)
                }
                Err(_) => return observe_error_result(ObserveError::InvalidOptions),
            };
            match record(histogram, crate::reml_unbox_float(value), &attributes) {
                Ok(()) => ok_unit(),
                Err(error) => observe_error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { observe_error_result(ObserveError::Internal) }),
    )
}

#[export_name = "reml_official_observe_shutdown_v1"]
pub extern "C" fn shutdown_v1(deadline: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            match crate::p50_deadline_gate(deadline) {
                crate::P50DeadlineGate::Open => {}
                crate::P50DeadlineGate::Expired => {
                    return observe_error_result(ObserveError::DeadlineExpired)
                }
                crate::P50DeadlineGate::Invalid => {
                    return observe_error_result(ObserveError::InvalidOptions)
                }
            }
            match shutdown_ready() {
                Ok(()) => ok_unit(),
                Err(error) => observe_error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { observe_error_result(ObserveError::Internal) }),
    )
}

#[export_name = "reml_official_observe_trace_span_v1"]
pub extern "C" fn trace_span_v1(name: *mut c_void, attributes: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(name) = crate::net_string_from_value(name) else {
                return trace_error_result(TraceError::InvalidContext);
            };
            let attributes = match metric_attributes(attributes) {
                Ok(attributes) => attributes,
                Err(BridgeError::LimitExceeded) => {
                    return trace_error_result(TraceError::LimitExceeded)
                }
                Err(_) => return trace_error_result(TraceError::InvalidContext),
            };
            match span(&name, &attributes) {
                Ok(span) => crate::reml_result_ok_payload(owner(span, release_span)),
                Err(error) => trace_error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { trace_error_result(TraceError::Internal) }),
    )
}

#[export_name = "reml_official_observe_trace_context_v1"]
pub extern "C" fn trace_context_v1() -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            match context() {
                Ok(context) => crate::reml_result_ok_payload(trace_context_value(&context)),
                Err(error) => trace_error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { trace_error_result(TraceError::Internal) }),
    )
}

#[export_name = "reml_official_observe_trace_event_v1"]
pub extern "C" fn trace_event_v1(
    span_value: *mut c_void,
    name: *mut c_void,
    attributes: *mut c_void,
) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(span) = payload::<Span>(span_value, SPAN_MAGIC) else {
                return trace_error_result(TraceError::InvalidContext);
            };
            let Some(name) = crate::net_string_from_value(name) else {
                return trace_error_result(TraceError::InvalidContext);
            };
            let attributes = match metric_attributes(attributes) {
                Ok(attributes) => attributes,
                Err(BridgeError::LimitExceeded) => {
                    return trace_error_result(TraceError::LimitExceeded)
                }
                Err(_) => return trace_error_result(TraceError::InvalidContext),
            };
            match event(span, &name, &attributes) {
                Ok(()) => ok_unit(),
                Err(error) => trace_error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { trace_error_result(TraceError::Internal) }),
    )
}

#[export_name = "reml_official_observe_trace_extract_v1"]
pub extern "C" fn trace_extract_v1(carrier: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(carrier) = header_map_from_value(carrier) else {
                return trace_error_result(TraceError::InvalidCarrier);
            };
            match extract(&carrier) {
                Ok(context) => crate::reml_result_ok_payload(trace_context_value(&context)),
                Err(error) => trace_error_result(error),
            }
        }))
        .unwrap_or_else(|_| unsafe { trace_error_result(TraceError::Internal) }),
    )
}

unsafe extern "C" {
    fn reml_call(callee: *mut c_void, argc: i64, argv: *mut *mut c_void) -> *mut c_void;
}

#[export_name = "reml_official_observe_trace_in_span_v1"]
pub extern "C" fn trace_in_span_v1(span_value: *mut c_void, run: *mut c_void) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(span) = payload::<Span>(span_value, SPAN_MAGIC) else {
                return std::ptr::null_mut();
            };
            let generation = match trace_running() {
                Ok(generation) => generation,
                Err(_) => return std::ptr::null_mut(),
            };
            if run.is_null()
                || span.cell.generation != generation
                || !span.cell.live.load(Ordering::Acquire)
            {
                return std::ptr::null_mut();
            }
            TRACE_STACK.with(|stack| stack.borrow_mut().push(span.cell.clone()));
            let _guard = TraceScopeGuard;
            let result = reml_call(run, 0, std::ptr::null_mut());
            if result.is_null()
                || crate::reml_get_type_tag(result) != crate::REML_TAG_ADT
                || (!crate::reml_is_ctor_tag(result, crate::RESULT_TAG_OK)
                    && !crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR))
            {
                if !result.is_null() {
                    crate::dec_ref(result);
                }
                return std::ptr::null_mut();
            }
            result
        }))
        .unwrap_or(std::ptr::null_mut()),
    )
}

#[export_name = "reml_official_observe_trace_inject_v1"]
pub extern "C" fn trace_inject_v1(
    context_value: *mut c_void,
    carrier_value: *mut c_void,
) -> *mut c_void {
    track(
        catch_unwind(AssertUnwindSafe(|| unsafe {
            let Some(context) = trace_context_from_value(context_value) else {
                return trace_error_result(TraceError::InvalidContext);
            };
            let Some(mut carrier) = header_map_from_value(carrier_value) else {
                return trace_error_result(TraceError::InvalidCarrier);
            };
            if let Err(error) = inject(&context, &mut carrier) {
                return trace_error_result(error);
            }
            let entries = header_entries_value(&carrier.entries);
            let replaced = crate::p50_record_replace_field(carrier_value, 0, entries);
            crate::dec_ref(entries);
            if !replaced {
                return trace_error_result(TraceError::InvalidCarrier);
            }
            ok_unit()
        }))
        .unwrap_or_else(|_| unsafe { trace_error_result(TraceError::Internal) }),
    )
}

#[export_name = "reml_official_observe_value_release_v1"]
pub extern "C" fn value_release_v1(value: *mut c_void) -> bool {
    if value.is_null()
        || !LIVE_RESULTS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&(value as usize))
    {
        return false;
    }
    unsafe { crate::dec_ref(value) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn bridge_lifecycle_rejects_cycles_and_expired_deadlines() {
        let bridge = diagnostic_to_log(DiagnosticLogOptions {
            include_notes: true,
            max_message_bytes: 128,
        });
        let handle = install(bridge.clone()).expect("install");
        assert!(matches!(
            install(bridge),
            Err(BridgeError::AlreadyInstalled)
        ));
        assert!(handle
            .forward(ObservedEvent {
                message: "diagnostic".into(),
                attributes: BTreeMap::new(),
                origin: None,
                hop: 0
            })
            .unwrap());
        assert!(!handle
            .forward(ObservedEvent {
                message: "loop".into(),
                attributes: BTreeMap::new(),
                origin: Some("official.observe.diagnostic_to_log".into()),
                hop: 1
            })
            .unwrap());
        assert_eq!(
            flush(&handle, Instant::now()),
            Err(BridgeError::DeadlineExpired)
        );
        flush(&handle, Instant::now() + Duration::from_secs(1)).unwrap();
        assert_eq!(handle.pending_len(), 0);
        detach(handle).unwrap();
    }

    #[test]
    fn security_bridge_always_redacts_secrets() {
        let handle = install(security_to_audit(SecurityAuditOptions {
            redact_all_values: false,
            max_attributes: 4,
        }))
        .unwrap();
        let mut attributes = BTreeMap::new();
        attributes.insert("auth.token".into(), "abc".into());
        handle
            .forward(ObservedEvent {
                message: "security".into(),
                attributes,
                origin: None,
                hop: 0,
            })
            .unwrap();
        let queue = handle.pending.lock().unwrap();
        assert_eq!(
            queue.front().unwrap().attributes["auth.token"],
            "[redacted]"
        );
    }

    #[test]
    fn metric_add_validates_before_atomic_update_and_preserves_state_on_overflow() {
        let counter = counter(
            "requests",
            MetricOptions {
                description: "requests".into(),
                unit: "count".into(),
                max_attributes: 2,
            },
        )
        .unwrap();
        add(&counter, 7, &BTreeMap::new()).unwrap();
        assert_eq!(counter.value(), 7);
        assert_eq!(
            add(&counter, u64::MAX, &BTreeMap::new()),
            Err(BridgeError::LimitExceeded)
        );
        assert_eq!(counter.value(), 7);
        let mut too_many = BTreeMap::new();
        too_many.insert("a".into(), MetricValue::Bool(true));
        too_many.insert("b".into(), MetricValue::Bool(true));
        too_many.insert("c".into(), MetricValue::Bool(true));
        assert_eq!(add(&counter, 1, &too_many), Err(BridgeError::LimitExceeded));
        assert_eq!(counter.value(), 7);
    }

    #[test]
    fn histogram_record_validates_bounds_before_atomic_update() {
        let histogram = histogram(
            "latency",
            HistogramOptions {
                description: "request latency".into(),
                unit: "ms".into(),
                bounds: vec![10.0, 100.0],
                max_attributes: 1,
            },
        )
        .unwrap();
        record(&histogram, 42.0, &BTreeMap::new()).unwrap();
        let state = histogram.cell.state.lock().unwrap();
        assert_eq!(state.count, 1);
        assert_eq!(state.sum, 42.0);
        assert_eq!(state.buckets, vec![0, 1, 0]);
        drop(state);
        assert_eq!(
            record(&histogram, f64::NAN, &BTreeMap::new()),
            Err(ObserveError::InvalidOptions)
        );
        assert_eq!(histogram.cell.state.lock().unwrap().count, 1);
    }

    #[test]
    fn trace_scope_restores_context_and_carrier_updates_are_transactional() {
        let trace_context = TraceContext {
            trace_id: "0123456789abcdef0123456789abcdef".into(),
            span_id: "0123456789abcdef".into(),
            sampled: true,
        };
        let span = test_span(trace_context.clone());
        let result: Result<(), &str> = in_span(&span, || {
            assert_eq!(context(), Ok(trace_context.clone()));
            event(&span, "work", &BTreeMap::new()).unwrap();
            Err("callback")
        });
        assert_eq!(result, Err("callback"));
        assert_eq!(context(), Err(TraceError::InvalidContext));
        assert_eq!(span.cell.events.lock().unwrap().len(), 1);

        let mut carrier = HeaderMap::default();
        inject(&trace_context, &mut carrier).unwrap();
        assert_eq!(extract(&carrier), Ok(trace_context));
        let before = carrier.clone();
        let invalid = TraceContext {
            trace_id: "0".repeat(32),
            span_id: "0".repeat(16),
            sampled: false,
        };
        assert_eq!(
            inject(&invalid, &mut carrier),
            Err(TraceError::InvalidContext)
        );
        assert_eq!(carrier, before);
    }

    #[test]
    fn trace_spans_create_unique_contexts_for_roots_and_current_parents() {
        let mut attributes = BTreeMap::new();
        attributes.insert("component".into(), MetricValue::Text("compiler".into()));
        let root = span("root", &attributes).expect("root span");
        assert_eq!(root.cell.name, "root");
        assert_eq!(root.cell.attributes, attributes);
        assert_eq!(root.cell.context.trace_id.len(), 32);
        assert_eq!(root.cell.context.span_id.len(), 16);
        assert!(root.cell.context.sampled);
        assert!(root
            .cell
            .context
            .trace_id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit()));
        assert!(root
            .cell
            .context
            .span_id
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit()));
        assert_eq!(context(), Err(TraceError::InvalidContext));

        let child = in_span(&root, || -> Result<Span, TraceError> {
            let child = span("child", &BTreeMap::new())?;
            assert_eq!(context(), Ok(root.cell.context.clone()));
            Ok(child)
        })
        .expect("child span");
        assert_eq!(child.cell.context.trace_id, root.cell.context.trace_id);
        assert_ne!(child.cell.context.span_id, root.cell.context.span_id);
        assert_eq!(child.cell.context.sampled, root.cell.context.sampled);
        assert_eq!(context(), Err(TraceError::InvalidContext));
    }

    #[test]
    fn trace_spans_and_events_reject_inputs_over_the_limit() {
        assert!(matches!(
            span("", &BTreeMap::new()),
            Err(TraceError::InvalidContext)
        ));
        let mut too_many = BTreeMap::new();
        for index in 0..=MAX_ATTRIBUTES {
            too_many.insert(format!("key-{index}"), MetricValue::Bool(true));
        }
        assert!(matches!(
            span("too-many", &too_many),
            Err(TraceError::LimitExceeded)
        ));

        let root = span("bounded", &BTreeMap::new()).expect("bounded span");
        let mut events = root.cell.events.lock().unwrap();
        events.resize_with(MAX_SPAN_EVENTS, || ObservedEvent {
            message: "existing".into(),
            attributes: BTreeMap::new(),
            origin: Some("official.observe.trace.event".into()),
            hop: 0,
        });
        drop(events);
        assert_eq!(
            event(&root, "overflow", &BTreeMap::new()),
            Err(TraceError::LimitExceeded)
        );
        assert_eq!(root.cell.events.lock().unwrap().len(), MAX_SPAN_EVENTS);
    }

    #[test]
    fn ffi_histogram_and_trace_carriers_round_trip_canonical_owners() {
        unsafe {
            let name = crate::runtime_box_string("latency.ffi");
            let bounds = crate::runtime_owned_list(vec![
                crate::reml_box_float(10.0),
                crate::reml_box_float(100.0),
            ]);
            let options = crate::runtime_owned_record(vec![
                crate::runtime_box_string("latency"),
                crate::runtime_box_string("ms"),
                bounds,
                crate::reml_box_i64(2),
            ]);
            let histogram_result = metric_histogram_v1(name, options);
            assert!(crate::reml_is_ctor_tag(
                histogram_result,
                crate::RESULT_TAG_OK
            ));
            let histogram = crate::reml_adt_payload(histogram_result);
            let attributes = crate::Map_u002Eempty_map();
            let value = crate::reml_box_float(42.0);
            let recorded = metric_record_v1(histogram, value, attributes);
            assert!(crate::reml_is_ctor_tag(recorded, crate::RESULT_TAG_OK));
            assert!(value_release_v1(recorded));
            assert!(value_release_v1(histogram_result));
            crate::dec_ref(name);
            crate::dec_ref(options);
            crate::dec_ref(attributes);
            crate::dec_ref(value);

            let span_name = crate::runtime_box_string("ffi.root");
            let span_attributes = crate::Map_u002Eempty_map();
            let span_result = trace_span_v1(span_name, span_attributes);
            assert!(crate::reml_is_ctor_tag(span_result, crate::RESULT_TAG_OK));
            let span_owner = crate::reml_adt_payload(span_result);
            let event_name = crate::runtime_box_string("ffi.event");
            let event_attributes = crate::Map_u002Eempty_map();
            let emitted = trace_event_v1(span_owner, event_name, event_attributes);
            assert!(crate::reml_is_ctor_tag(emitted, crate::RESULT_TAG_OK));
            assert!(value_release_v1(emitted));
            assert!(value_release_v1(span_result));
            assert!(!value_release_v1(span_result));
            crate::dec_ref(span_name);
            crate::dec_ref(span_attributes);
            crate::dec_ref(event_name);
            crate::dec_ref(event_attributes);

            let context_value = trace_context_value(&TraceContext {
                trace_id: "0123456789abcdef0123456789abcdef".into(),
                span_id: "0123456789abcdef".into(),
                sampled: true,
            });
            let empty = crate::Map_u002Eempty_map();
            let carrier = crate::runtime_owned_record(vec![empty]);
            let injected = trace_inject_v1(context_value, carrier);
            assert!(crate::reml_is_ctor_tag(injected, crate::RESULT_TAG_OK));
            assert!(value_release_v1(injected));
            let extracted = trace_extract_v1(carrier);
            assert!(crate::reml_is_ctor_tag(extracted, crate::RESULT_TAG_OK));
            let extracted_context = crate::reml_adt_payload(extracted);
            assert_eq!(
                trace_context_from_value(extracted_context),
                Some(TraceContext {
                    trace_id: "0123456789abcdef0123456789abcdef".into(),
                    span_id: "0123456789abcdef".into(),
                    sampled: true,
                })
            );
            assert!(value_release_v1(extracted));
            crate::dec_ref(context_value);
            crate::dec_ref(carrier);
        }
    }

    #[test]
    fn ffi_flush_checks_deadline_carriers_and_release_rejects_double_release() {
        let handle = install(diagnostic_to_log(DiagnosticLogOptions {
            include_notes: false,
            max_message_bytes: 128,
        }))
        .unwrap();
        let handle = track(owner(handle, release_handle));
        let deadline = crate::p50_deadline_owner(Duration::ZERO);

        let result = bridge_flush_v1(handle, deadline);
        assert!(unsafe { crate::reml_is_ctor_tag(result, crate::RESULT_TAG_ERR) });
        let error = unsafe { crate::reml_adt_payload(result) };
        let tag = (0..=6).find(|tag| unsafe { crate::reml_is_ctor_tag(error, *tag) });
        assert_eq!(tag, Some(error_tag(BridgeError::DeadlineExpired)));
        assert!(value_release_v1(result));
        assert!(!value_release_v1(result));

        let invalid = bridge_flush_v1(handle, std::ptr::null_mut());
        assert!(unsafe { crate::reml_is_ctor_tag(invalid, crate::RESULT_TAG_ERR) });
        let error = unsafe { crate::reml_adt_payload(invalid) };
        let tag = (0..=6).find(|tag| unsafe { crate::reml_is_ctor_tag(error, *tag) });
        assert_eq!(tag, Some(error_tag(BridgeError::InvalidOptions)));
        assert!(value_release_v1(invalid));

        let detached = bridge_detach_v1(handle);
        assert!(unsafe { crate::reml_is_ctor_tag(detached, crate::RESULT_TAG_OK) });
        assert!(value_release_v1(detached));
        assert!(value_release_v1(handle));
        unsafe { crate::dec_ref(deadline) };
    }
}
