//! Deterministic in-memory provider for `reml-official-db`.
//!
//! Exercises the package ABI and resource lifecycle as an in-memory fixture.
//! Registers each resource with a kind and provider generation
//! instead of connecting to a production database.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ffi::c_void;
use std::fmt;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use once_cell::sync::Lazy;

use crate::abi::{
    into_abi_handle, release_abi_handle, take_abi_handle, with_abi_handle_ref, AbiHandleKind,
};

mod reml_abi;

static NEXT_PROVIDER_GENERATION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, PartialEq, Eq)]
pub struct SecretText(String);

impl SecretText {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    fn expose_to_provider(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SecretText([REDACTED])")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectOptions {
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolOptions {
    pub maximum_connections: usize,
}

impl Default for PoolOptions {
    fn default() -> Self {
        Self {
            maximum_connections: 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbHealth {
    Healthy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbErrorKind {
    UnsupportedUrl,
    InvalidOptions,
    PoolExhausted,
    DeadlineExceeded,
    InvalidParameter,
    MissingParameter,
    EncodeFailure,
    StaleResource,
    AlreadyClosed,
    ResourceKindMismatch,
    ForeignProvider,
    InvalidDriver,
    DuplicateDriver,
    InvalidQuery,
    UnknownColumn,
    DecodeFailure,
    TransactionConflict,
    InvalidSavepoint,
    CallbackFailure,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbError {
    pub code: &'static str,
    pub kind: DbErrorKind,
    pub parameter: Option<String>,
}

impl DbError {
    fn new(kind: DbErrorKind) -> Self {
        let code = match kind {
            DbErrorKind::UnsupportedUrl => "official.db.unsupported_url",
            DbErrorKind::InvalidOptions => "official.db.invalid_options",
            DbErrorKind::PoolExhausted => "official.db.pool_exhausted",
            DbErrorKind::DeadlineExceeded => "official.db.deadline_exceeded",
            DbErrorKind::InvalidParameter => "official.db.invalid_parameter",
            DbErrorKind::MissingParameter => "official.db.missing_parameter",
            DbErrorKind::EncodeFailure => "official.db.encode_failure",
            DbErrorKind::StaleResource => "official.db.stale_resource",
            DbErrorKind::AlreadyClosed => "official.db.already_closed",
            DbErrorKind::ResourceKindMismatch => "official.db.resource_kind_mismatch",
            DbErrorKind::ForeignProvider => "official.db.foreign_provider",
            DbErrorKind::InvalidDriver => "official.db.invalid_driver",
            DbErrorKind::DuplicateDriver => "official.db.duplicate_driver",
            DbErrorKind::InvalidQuery => "official.db.invalid_query",
            DbErrorKind::UnknownColumn => "official.db.unknown_column",
            DbErrorKind::DecodeFailure => "official.db.decode_failure",
            DbErrorKind::TransactionConflict => "official.db.transaction_conflict",
            DbErrorKind::InvalidSavepoint => "official.db.invalid_savepoint",
            DbErrorKind::CallbackFailure => "official.db.callback_failure",
        };
        Self {
            code,
            kind,
            parameter: None,
        }
    }

    fn missing_parameter(name: &str) -> Self {
        Self {
            parameter: Some(name.into()),
            ..Self::new(DbErrorKind::MissingParameter)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResourceKind {
    Connection,
    Pool,
    PooledConnection,
    Statement,
    RowStream,
    Transaction,
    Savepoint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ResourceToken {
    id: u64,
    provider_generation: u64,
    kind: ResourceKind,
}

/// Sealed provider bridge for `DbResource`, with construction reserved for the provider.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DbResourceIdentity {
    id: u64,
    provider_generation: u64,
    kind: u8,
}

macro_rules! resource_type {
    ($name:ident, $kind:ident) => {
        #[derive(Debug, PartialEq, Eq)]
        pub struct $name(ResourceToken);

        impl DbResource for $name {
            fn resource_identity(&self) -> DbResourceIdentity {
                DbResourceIdentity {
                    id: self.0.id,
                    provider_generation: self.0.provider_generation,
                    kind: self.0.kind as u8,
                }
            }
        }

        impl $name {
            fn new(id: u64, provider_generation: u64) -> Self {
                Self(ResourceToken {
                    id,
                    provider_generation,
                    kind: ResourceKind::$kind,
                })
            }

            #[allow(dead_code, reason = "後続package APIが同じopaque ownerを検証する")]
            fn token(&self) -> &ResourceToken {
                &self.0
            }
        }
    };
}

resource_type!(Connection, Connection);
resource_type!(Pool, Pool);
resource_type!(PooledConnection, PooledConnection);
resource_type!(Statement, Statement);
resource_type!(RowStream, RowStream);
resource_type!(Transaction, Transaction);
resource_type!(Savepoint, Savepoint);

mod sealed {
    pub trait Sealed {}
}

pub trait DbResource: sealed::Sealed {
    #[doc(hidden)]
    fn resource_identity(&self) -> DbResourceIdentity;
}

impl sealed::Sealed for Connection {}
impl sealed::Sealed for Pool {}
impl sealed::Sealed for PooledConnection {}
impl sealed::Sealed for Statement {}
impl sealed::Sealed for RowStream {}
impl sealed::Sealed for Transaction {}
impl sealed::Sealed for Savepoint {}

pub trait DbSession: sealed::Sealed {
    #[doc(hidden)]
    fn session_identity(&self) -> DbResourceIdentity;
}

impl DbSession for Connection {
    fn session_identity(&self) -> DbResourceIdentity {
        self.resource_identity()
    }
}

impl DbSession for PooledConnection {
    fn session_identity(&self) -> DbResourceIdentity {
        self.resource_identity()
    }
}

impl DbSession for Transaction {
    fn session_identity(&self) -> DbResourceIdentity {
        self.resource_identity()
    }
}

pub trait DbEncode {
    fn encode(&self) -> Result<Vec<u8>, DbError>;
}

impl DbEncode for i64 {
    fn encode(&self) -> Result<Vec<u8>, DbError> {
        Ok(self.to_le_bytes().to_vec())
    }
}

impl DbEncode for str {
    fn encode(&self) -> Result<Vec<u8>, DbError> {
        Ok(self.as_bytes().to_vec())
    }
}

pub trait DbDecode: Sized {
    fn decode(bytes: &[u8]) -> Result<Self, DbError>;
}

impl DbDecode for i64 {
    fn decode(bytes: &[u8]) -> Result<Self, DbError> {
        let bytes: [u8; 8] = bytes
            .try_into()
            .map_err(|_| DbError::new(DbErrorKind::DecodeFailure))?;
        Ok(Self::from_le_bytes(bytes))
    }
}

impl DbDecode for String {
    fn decode(bytes: &[u8]) -> Result<Self, DbError> {
        String::from_utf8(bytes.to_vec()).map_err(|_| DbError::new(DbErrorKind::DecodeFailure))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Column {
    Name(String),
    Index(usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    fields: Vec<(String, Vec<u8>)>,
}

impl Row {
    fn new(fields: Vec<(String, Vec<u8>)>) -> Self {
        Self { fields }
    }

    fn bytes(&self, column: &Column) -> Result<&[u8], DbError> {
        match column {
            Column::Name(name) => self
                .fields
                .iter()
                .find(|(candidate, _)| candidate == name)
                .map(|(_, value)| value.as_slice()),
            Column::Index(index) => self.fields.get(*index).map(|(_, value)| value.as_slice()),
        }
        .ok_or_else(|| DbError::new(DbErrorKind::UnknownColumn))
    }
}

pub trait RowDecode: Sized {
    fn decode_row(row: &Row) -> Result<Self, DbError>;
}

impl RowDecode for Row {
    fn decode_row(row: &Row) -> Result<Self, DbError> {
        Ok(row.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecuteResult {
    pub rows_affected: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryOptions {
    pub maximum_rows: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransactionOptions {
    pub read_only: bool,
}

impl Default for QueryOptions {
    fn default() -> Self {
        Self { maximum_rows: 64 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Driver {
    scheme: String,
}

impl Driver {
    pub fn new(scheme: impl Into<String>) -> Result<Self, DbError> {
        let scheme = scheme.into();
        if scheme.is_empty()
            || !scheme
                .chars()
                .all(|character| character == '-' || character.is_ascii_lowercase())
        {
            return Err(DbError::new(DbErrorKind::InvalidDriver));
        }
        Ok(Self { scheme })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter(String);

impl Parameter {
    pub fn named(name: impl Into<String>) -> Result<Self, DbError> {
        let name = name.into();
        if name.is_empty()
            || !name
                .chars()
                .all(|character| character == '_' || character.is_ascii_alphanumeric())
        {
            return Err(DbError::new(DbErrorKind::InvalidParameter));
        }
        Ok(Self(name))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationPlan<T> {
    pub steps: Vec<T>,
    pub fail_at: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub applied_steps: usize,
    pub committed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationError {
    pub code: &'static str,
    pub failed_step: Option<usize>,
    pub rolled_back: bool,
}

#[derive(Debug)]
enum ResourceState {
    Connection,
    Pool {
        capacity: usize,
        leased: usize,
    },
    PooledConnection {
        pool_id: u64,
    },
    Statement(PreparedStatement),
    RowStream {
        rows: Vec<Row>,
        cursor: usize,
    },
    Transaction {
        connection_id: u64,
        savepoints: Vec<u64>,
    },
    Savepoint {
        transaction_id: u64,
        name: String,
    },
}

#[derive(Debug, Clone)]
struct PreparedStatement {
    sql: String,
    parameters: Vec<String>,
    bindings: BTreeMap<String, Vec<u8>>,
}

impl PreparedStatement {
    fn new(sql: &str) -> Self {
        Self {
            sql: sql.into(),
            parameters: query_parameters(sql),
            bindings: BTreeMap::new(),
        }
    }

    fn resolve_arguments<'a>(
        &'a self,
        arguments: &'a BTreeMap<String, Vec<u8>>,
    ) -> Result<BTreeMap<&'a str, &'a [u8]>, DbError> {
        for name in arguments.keys() {
            Parameter::named(name.as_str())?;
        }
        let borrowed = |(name, bytes): (&'a String, &'a Vec<u8>)| (name.as_str(), bytes.as_slice());
        let mut bindings: BTreeMap<_, _> = self.bindings.iter().map(borrowed).collect();
        bindings.extend(arguments.iter().map(borrowed));
        if let Some(name) = self
            .parameters
            .iter()
            .find(|name| !bindings.contains_key(name.as_str()))
        {
            return Err(DbError::missing_parameter(name));
        }
        Ok(bindings)
    }
}

fn query_parameters(sql: &str) -> Vec<String> {
    let mut sql = sql.as_bytes().iter().copied().peekable();
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    while let Some(token) = sql.next() {
        match token {
            b'\'' | b'"' | b'`' => {
                while let Some(character) = sql.next() {
                    if character == token && sql.next_if_eq(&token).is_none() {
                        break;
                    }
                }
            }
            b'-' if sql.next_if_eq(&b'-').is_some() => {
                while sql.next().is_some_and(|byte| byte != b'\n') {}
            }
            b'/' if sql.next_if_eq(&b'*').is_some() => {
                let mut depth = 1;
                while let Some(byte) = sql.next() {
                    if byte == b'/' && sql.next_if_eq(&b'*').is_some() {
                        depth += 1;
                    } else if byte == b'*' && sql.next_if_eq(&b'/').is_some() {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                }
            }
            b':' if sql.next_if_eq(&b':').is_none() => {
                let mut name = String::new();
                while let Some(byte) =
                    sql.next_if(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                {
                    name.push(char::from(byte));
                }
                if !name.is_empty() && seen.insert(name.clone()) {
                    names.push(name);
                }
            }
            _ => {}
        }
    }
    names
}

impl ResourceState {
    fn kind(&self) -> ResourceKind {
        match self {
            Self::Connection => ResourceKind::Connection,
            Self::Pool { .. } => ResourceKind::Pool,
            Self::PooledConnection { .. } => ResourceKind::PooledConnection,
            Self::Statement(_) => ResourceKind::Statement,
            Self::RowStream { .. } => ResourceKind::RowStream,
            Self::Transaction { .. } => ResourceKind::Transaction,
            Self::Savepoint { .. } => ResourceKind::Savepoint,
        }
    }
}

struct Registry {
    next_id: u64,
    live: HashMap<u64, ResourceState>,
    closed: HashSet<u64>,
    drivers: HashSet<String>,
    active_transactions: HashMap<u64, u64>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            next_id: 0,
            live: HashMap::new(),
            closed: HashSet::new(),
            drivers: HashSet::from(["memory".to_string()]),
            active_transactions: HashMap::new(),
        }
    }
}

pub struct InMemoryDbProvider {
    generation: u64,
    registry: Mutex<Registry>,
}

impl Default for InMemoryDbProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryDbProvider {
    pub fn new() -> Self {
        Self {
            generation: NEXT_PROVIDER_GENERATION
                .fetch_add(1, Ordering::Relaxed)
                .max(1),
            registry: Mutex::new(Registry::default()),
        }
    }

    pub fn connect(
        &self,
        url: &SecretText,
        _options: &ConnectOptions,
    ) -> Result<Connection, DbError> {
        if !url.expose_to_provider().starts_with("memory:") {
            return Err(DbError::new(DbErrorKind::UnsupportedUrl));
        }
        let id = self.insert(ResourceState::Connection);
        Ok(Connection::new(id, self.generation))
    }

    pub fn pool(&self, url: &SecretText, options: &PoolOptions) -> Result<Pool, DbError> {
        if !url.expose_to_provider().starts_with("memory:") {
            return Err(DbError::new(DbErrorKind::UnsupportedUrl));
        }
        if options.maximum_connections == 0 {
            return Err(DbError::new(DbErrorKind::InvalidOptions));
        }
        let id = self.insert(ResourceState::Pool {
            capacity: options.maximum_connections,
            leased: 0,
        });
        Ok(Pool::new(id, self.generation))
    }

    pub fn acquire(
        &self,
        pool: &Pool,
        deadline: Option<Instant>,
    ) -> Result<PooledConnection, DbError> {
        self.validate_token(pool.token(), ResourceKind::Pool)?;
        if deadline.is_some_and(|deadline| deadline <= Instant::now()) {
            return Err(DbError::new(DbErrorKind::DeadlineExceeded));
        }
        let mut registry = self.registry.lock().expect("official DB registry");
        let ResourceState::Pool { capacity, leased } = registry
            .live
            .get_mut(&pool.token().id)
            .expect("validated pool")
        else {
            unreachable!("validated pool kind")
        };
        if *leased >= *capacity {
            return Err(DbError::new(DbErrorKind::PoolExhausted));
        }
        *leased += 1;
        let pool_id = pool.token().id;
        let id = Self::insert_locked(&mut registry, ResourceState::PooledConnection { pool_id });
        Ok(PooledConnection::new(id, self.generation))
    }

    pub fn health(&self, connection: &Connection) -> Result<DbHealth, DbError> {
        self.validate_token(connection.token(), ResourceKind::Connection)?;
        Ok(DbHealth::Healthy)
    }

    pub fn close<T: DbResource>(&self, resource: T) -> Result<(), DbError> {
        let identity = resource.resource_identity();
        self.validate_provider(identity.provider_generation)?;
        let mut registry = self.registry.lock().expect("official DB registry");
        if registry.closed.contains(&identity.id) {
            return Err(DbError::new(DbErrorKind::AlreadyClosed));
        }
        let Some(state) = registry.live.remove(&identity.id) else {
            return Err(DbError::new(DbErrorKind::StaleResource));
        };
        if state.kind() as u8 != identity.kind {
            registry.live.insert(identity.id, state);
            return Err(DbError::new(DbErrorKind::ResourceKindMismatch));
        }
        if let ResourceState::PooledConnection { pool_id } = state {
            if let Some(ResourceState::Pool { leased, .. }) = registry.live.get_mut(&pool_id) {
                *leased = leased.saturating_sub(1);
            }
        } else if let ResourceState::Transaction {
            connection_id,
            savepoints,
        } = state
        {
            registry.active_transactions.remove(&connection_id);
            for savepoint_id in savepoints {
                registry.live.remove(&savepoint_id);
                registry.closed.insert(savepoint_id);
            }
        } else if let ResourceState::Savepoint { transaction_id, .. } = state {
            if let Some(ResourceState::Transaction { savepoints, .. }) =
                registry.live.get_mut(&transaction_id)
            {
                savepoints.retain(|savepoint_id| *savepoint_id != identity.id);
            }
        }
        registry.closed.insert(identity.id);
        Ok(())
    }

    pub fn bind<T: DbEncode + ?Sized>(
        &self,
        statement: &Statement,
        name: &Parameter,
        value: &T,
    ) -> Result<Statement, DbError> {
        self.validate_token(statement.token(), ResourceKind::Statement)?;
        let encoded = value.encode()?;
        let mut registry = self.registry.lock().expect("official DB registry");
        let mut next = read_statement(&registry, statement)?.clone();
        next.bindings.insert(name.0.clone(), encoded);
        let id = Self::insert_locked(&mut registry, ResourceState::Statement(next));
        Ok(Statement::new(id, self.generation))
    }

    pub fn close_query(&self, rows: RowStream) -> Result<(), DbError> {
        self.close(rows)
    }

    pub fn register_driver(&self, driver: Driver) -> Result<(), DbError> {
        let mut registry = self.registry.lock().expect("official DB registry");
        if !registry.drivers.insert(driver.scheme) {
            return Err(DbError::new(DbErrorKind::DuplicateDriver));
        }
        Ok(())
    }

    pub fn release(&self, connection: PooledConnection) -> Result<(), DbError> {
        self.validate_token(connection.token(), ResourceKind::PooledConnection)?;
        // Closing the pool prevents new acquisitions but permits outstanding lease releases.
        // Decrement the leased count only while the parent pool is live, so a lease is still
        // releasable after graceful pool shutdown.
        self.close(connection)
    }

    pub fn begin(
        &self,
        connection: &mut Connection,
        _options: &TransactionOptions,
    ) -> Result<Transaction, DbError> {
        self.validate_token(connection.token(), ResourceKind::Connection)?;
        let connection_id = connection.token().id;
        let mut registry = self.registry.lock().expect("official DB registry");
        if registry.active_transactions.contains_key(&connection_id) {
            return Err(DbError::new(DbErrorKind::TransactionConflict));
        }
        let id = Self::insert_locked(
            &mut registry,
            ResourceState::Transaction {
                connection_id,
                savepoints: Vec::new(),
            },
        );
        registry.active_transactions.insert(connection_id, id);
        Ok(Transaction::new(id, self.generation))
    }

    pub fn commit(&self, transaction: Transaction) -> Result<(), DbError> {
        self.close(transaction)
    }

    pub fn rollback(&self, transaction: Transaction) -> Result<(), DbError> {
        self.close(transaction)
    }

    pub fn savepoint(
        &self,
        transaction: &mut Transaction,
        name: &str,
    ) -> Result<Savepoint, DbError> {
        self.validate_token(transaction.token(), ResourceKind::Transaction)?;
        if name.trim().is_empty() {
            return Err(DbError::new(DbErrorKind::InvalidSavepoint));
        }
        let transaction_id = transaction.token().id;
        let mut registry = self.registry.lock().expect("official DB registry");
        let existing = match registry.live.get(&transaction_id) {
            Some(ResourceState::Transaction { savepoints, .. }) => savepoints.clone(),
            _ => return Err(DbError::new(DbErrorKind::StaleResource)),
        };
        if existing.iter().any(|id| {
            matches!(
                registry.live.get(id),
                Some(ResourceState::Savepoint { name: candidate, .. }) if candidate == name
            )
        }) {
            return Err(DbError::new(DbErrorKind::InvalidSavepoint));
        }
        let id = Self::insert_locked(
            &mut registry,
            ResourceState::Savepoint {
                transaction_id,
                name: name.to_string(),
            },
        );
        let Some(ResourceState::Transaction { savepoints, .. }) =
            registry.live.get_mut(&transaction_id)
        else {
            unreachable!("validated transaction")
        };
        savepoints.push(id);
        Ok(Savepoint::new(id, self.generation))
    }

    pub fn rollback_to(
        &self,
        transaction: &mut Transaction,
        savepoint: &Savepoint,
    ) -> Result<(), DbError> {
        self.validate_token(transaction.token(), ResourceKind::Transaction)?;
        self.validate_token(savepoint.token(), ResourceKind::Savepoint)?;
        let transaction_id = transaction.token().id;
        let savepoint_id = savepoint.token().id;
        let mut registry = self.registry.lock().expect("official DB registry");
        let Some(ResourceState::Savepoint {
            transaction_id: owner,
            ..
        }) = registry.live.get(&savepoint_id)
        else {
            return Err(DbError::new(DbErrorKind::InvalidSavepoint));
        };
        if *owner != transaction_id {
            return Err(DbError::new(DbErrorKind::InvalidSavepoint));
        }
        let discarded = {
            let Some(ResourceState::Transaction { savepoints, .. }) =
                registry.live.get_mut(&transaction_id)
            else {
                return Err(DbError::new(DbErrorKind::StaleResource));
            };
            let Some(position) = savepoints.iter().position(|id| *id == savepoint_id) else {
                return Err(DbError::new(DbErrorKind::InvalidSavepoint));
            };
            savepoints.split_off(position + 1)
        };
        for id in discarded {
            registry.live.remove(&id);
            registry.closed.insert(id);
        }
        Ok(())
    }

    pub fn with_transaction<T, F>(
        &self,
        connection: &mut Connection,
        options: &TransactionOptions,
        run: F,
    ) -> Result<T, DbError>
    where
        F: FnOnce(&mut Transaction) -> Result<T, DbError>,
    {
        let mut transaction = self.begin(connection, options)?;
        let result = catch_unwind(AssertUnwindSafe(|| run(&mut transaction)));
        match result {
            Ok(Ok(value)) => {
                self.commit(transaction)?;
                Ok(value)
            }
            Ok(Err(error)) => {
                let _ = self.rollback(transaction);
                Err(error)
            }
            Err(_) => {
                let _ = self.rollback(transaction);
                Err(DbError::new(DbErrorKind::CallbackFailure))
            }
        }
    }

    pub fn prepare<C: DbSession + ?Sized>(
        &self,
        connection: &mut C,
        sql: &str,
    ) -> Result<Statement, DbError> {
        let mut registry = self.registry.lock().expect("official DB registry");
        self.validate_session(&registry, connection)?;
        if sql.trim().is_empty() {
            return Err(DbError::new(DbErrorKind::InvalidQuery));
        }
        let id = Self::insert_locked(
            &mut registry,
            ResourceState::Statement(PreparedStatement::new(sql)),
        );
        Ok(Statement::new(id, self.generation))
    }

    pub fn execute<C: DbSession + ?Sized>(
        &self,
        connection: &mut C,
        statement: &Statement,
        deadline: Option<Instant>,
    ) -> Result<ExecuteResult, DbError> {
        self.execute_with_args(connection, statement, &BTreeMap::new(), deadline)
    }

    pub fn execute_with_args<C: DbSession + ?Sized>(
        &self,
        connection: &mut C,
        statement: &Statement,
        arguments: &BTreeMap<String, Vec<u8>>,
        deadline: Option<Instant>,
    ) -> Result<ExecuteResult, DbError> {
        let registry = self.registry.lock().expect("official DB registry");
        self.validate_session(&registry, connection)?;
        self.validate_provider(statement.token().provider_generation)?;
        let statement = read_statement(&registry, statement)?;
        if deadline.is_some_and(|value| value <= Instant::now()) {
            return Err(DbError::new(DbErrorKind::DeadlineExceeded));
        }
        statement.resolve_arguments(arguments)?;
        Ok(ExecuteResult { rows_affected: 1 })
    }

    pub fn query<C: DbSession + ?Sized>(
        &self,
        connection: &mut C,
        statement: &Statement,
        options: &QueryOptions,
    ) -> Result<RowStream, DbError> {
        self.query_with_args(connection, statement, &BTreeMap::new(), options)
    }

    pub fn query_with_args<C: DbSession + ?Sized>(
        &self,
        connection: &mut C,
        statement: &Statement,
        arguments: &BTreeMap<String, Vec<u8>>,
        options: &QueryOptions,
    ) -> Result<RowStream, DbError> {
        let mut registry = self.registry.lock().expect("official DB registry");
        self.validate_session(&registry, connection)?;
        self.validate_provider(statement.token().provider_generation)?;
        let snapshot = read_statement(&registry, statement)?;
        if options.maximum_rows == 0 {
            return Err(DbError::new(DbErrorKind::InvalidOptions));
        }
        let bindings = snapshot.resolve_arguments(arguments)?;
        let mut fields = vec![("sql".to_string(), snapshot.sql.as_bytes().to_vec())];
        fields.extend(
            bindings
                .into_iter()
                .map(|(name, value)| (name.into(), value.to_vec())),
        );
        let id = Self::insert_locked(
            &mut registry,
            ResourceState::RowStream {
                rows: vec![Row::new(fields)],
                cursor: 0,
            },
        );
        Ok(RowStream::new(id, self.generation))
    }

    pub fn next(&self, rows: &mut RowStream) -> Result<Option<Row>, DbError> {
        self.validate_provider(rows.token().provider_generation)?;
        let mut registry = self.registry.lock().expect("official DB registry");
        let id = rows.token().id;
        let (rows, cursor) = match registry.live.get_mut(&id) {
            Some(ResourceState::RowStream { rows, cursor }) => (rows, cursor),
            Some(_) => return Err(DbError::new(DbErrorKind::ResourceKindMismatch)),
            None => return Err(missing_resource(&registry, id)),
        };
        let row = rows.get(*cursor).cloned();
        *cursor = cursor.saturating_add(1);
        Ok(row)
    }

    pub fn get<T: DbDecode>(&self, row: &Row, column: &Column) -> Result<T, DbError> {
        T::decode(row.bytes(column)?)
    }

    pub fn decode<T: RowDecode>(&self, row: &Row) -> Result<T, DbError> {
        T::decode_row(row)
    }

    pub fn apply_migration<T>(
        &self,
        connection: &mut Connection,
        plan: &MigrationPlan<T>,
        deadline: Instant,
    ) -> Result<MigrationReport, MigrationError> {
        self.validate_token(connection.token(), ResourceKind::Connection)
            .map_err(|_| MigrationError {
                code: "official.db.migration.invalid_connection",
                failed_step: None,
                rolled_back: true,
            })?;
        if deadline <= Instant::now() {
            return Err(MigrationError {
                code: "official.db.migration.deadline_exceeded",
                failed_step: None,
                rolled_back: true,
            });
        }
        if let Some(index) = plan.fail_at.filter(|index| *index < plan.steps.len()) {
            return Err(MigrationError {
                code: "official.db.migration.step_failed",
                failed_step: Some(index),
                rolled_back: true,
            });
        }
        Ok(MigrationReport {
            applied_steps: plan.steps.len(),
            committed: true,
        })
    }

    /// Fixture constructor for a statement owner until the query API is connected.
    pub fn fixture_statement(&self) -> Statement {
        let id = self.insert(ResourceState::Statement(PreparedStatement::new("fixture")));
        Statement::new(id, self.generation)
    }

    /// Fixture constructor for a row stream owner until the query API is connected.
    pub fn fixture_row_stream(&self) -> RowStream {
        let id = self.insert(ResourceState::RowStream {
            rows: Vec::new(),
            cursor: 0,
        });
        RowStream::new(id, self.generation)
    }

    fn insert(&self, state: ResourceState) -> u64 {
        Self::insert_locked(
            &mut self.registry.lock().expect("official DB registry"),
            state,
        )
    }

    fn insert_locked(registry: &mut Registry, state: ResourceState) -> u64 {
        registry.next_id = registry.next_id.saturating_add(1).max(1);
        let id = registry.next_id;
        registry.live.insert(id, state);
        id
    }

    fn validate_provider(&self, provider_generation: u64) -> Result<(), DbError> {
        if provider_generation != self.generation {
            return Err(DbError::new(DbErrorKind::ForeignProvider));
        }
        Ok(())
    }

    fn validate_token(&self, token: &ResourceToken, expected: ResourceKind) -> Result<(), DbError> {
        self.validate_provider(token.provider_generation)?;
        if token.kind != expected {
            return Err(DbError::new(DbErrorKind::ResourceKindMismatch));
        }
        let registry = self.registry.lock().expect("official DB registry");
        if registry.closed.contains(&token.id) {
            return Err(DbError::new(DbErrorKind::AlreadyClosed));
        }
        match registry.live.get(&token.id) {
            Some(state) if state.kind() == expected => Ok(()),
            Some(_) => Err(DbError::new(DbErrorKind::ResourceKindMismatch)),
            None => Err(DbError::new(DbErrorKind::StaleResource)),
        }
    }

    fn validate_session<C: DbSession + ?Sized>(
        &self,
        registry: &Registry,
        session: &C,
    ) -> Result<(), DbError> {
        let identity = session.session_identity();
        self.validate_provider(identity.provider_generation)?;
        let expected = match identity.kind {
            value if value == ResourceKind::Connection as u8 => ResourceKind::Connection,
            value if value == ResourceKind::PooledConnection as u8 => {
                ResourceKind::PooledConnection
            }
            value if value == ResourceKind::Transaction as u8 => ResourceKind::Transaction,
            _ => return Err(DbError::new(DbErrorKind::ResourceKindMismatch)),
        };
        validate_live_id(registry, identity.id, expected)
    }
}

fn validate_live_id(registry: &Registry, id: u64, expected: ResourceKind) -> Result<(), DbError> {
    match registry.live.get(&id) {
        Some(state) if state.kind() == expected => Ok(()),
        Some(_) => Err(DbError::new(DbErrorKind::ResourceKindMismatch)),
        None => Err(missing_resource(registry, id)),
    }
}

fn missing_resource(registry: &Registry, id: u64) -> DbError {
    DbError::new(if registry.closed.contains(&id) {
        DbErrorKind::AlreadyClosed
    } else {
        DbErrorKind::StaleResource
    })
}

fn read_statement<'a>(
    registry: &'a Registry,
    statement: &Statement,
) -> Result<&'a PreparedStatement, DbError> {
    let id = statement.token().id;
    match registry.live.get(&id) {
        Some(ResourceState::Statement(value)) => Ok(value),
        Some(_) => Err(DbError::new(DbErrorKind::ResourceKindMismatch)),
        None => Err(missing_resource(registry, id)),
    }
}

static ABI_PROVIDER: Lazy<InMemoryDbProvider> = Lazy::new(InMemoryDbProvider::new);

#[derive(Debug)]
#[allow(
    dead_code,
    reason = "package artifact glue constructs every ABI value variant; core runtime only exports consumers"
)]
enum OfficialDbAbiValue {
    Text(String),
    SecretText(SecretText),
    ConnectOptions(ConnectOptions),
    PoolOptions(PoolOptions),
    QueryOptions(QueryOptions),
    TransactionOptions(TransactionOptions),
    Driver(Driver),
    Column(Column),
    Deadline(Option<Instant>),
    Connection(Connection),
    Pool(Pool),
    PooledConnection(PooledConnection),
    Statement(Statement),
    RowStream(RowStream),
    Transaction(Transaction),
    Savepoint(Savepoint),
    Parameter(Parameter),
    Encoded(AbiEncoded),
    Row(Row),
    OptionalRow(Option<Row>),
    Decoded(Vec<u8>),
    ExecuteResult(ExecuteResult),
    TransactionCallback(fn(&mut Transaction) -> Result<Vec<u8>, DbError>),
    MigrationPlan(MigrationPlan<Vec<u8>>),
    DbResult(Result<Box<OfficialDbAbiValue>, DbError>),
    MigrationResult(Result<MigrationReport, MigrationError>),
    Health(DbHealth),
    Unit,
}

#[derive(Debug, Clone)]
struct AbiEncoded(Vec<u8>);

#[derive(Debug)]
struct AbiSession(ResourceToken);

impl sealed::Sealed for AbiSession {}

impl DbSession for AbiSession {
    fn session_identity(&self) -> DbResourceIdentity {
        DbResourceIdentity {
            id: self.0.id,
            provider_generation: self.0.provider_generation,
            kind: self.0.kind as u8,
        }
    }
}

fn abi_session(value: &OfficialDbAbiValue) -> Option<AbiSession> {
    let identity = match value {
        OfficialDbAbiValue::Connection(value) => value.resource_identity(),
        OfficialDbAbiValue::PooledConnection(value) => value.resource_identity(),
        OfficialDbAbiValue::Transaction(value) => value.resource_identity(),
        _ => return None,
    };
    let kind = if identity.kind == ResourceKind::Connection as u8 {
        ResourceKind::Connection
    } else if identity.kind == ResourceKind::PooledConnection as u8 {
        ResourceKind::PooledConnection
    } else if identity.kind == ResourceKind::Transaction as u8 {
        ResourceKind::Transaction
    } else {
        return None;
    };
    Some(AbiSession(ResourceToken {
        id: identity.id,
        provider_generation: identity.provider_generation,
        kind,
    }))
}

impl DbEncode for AbiEncoded {
    fn encode(&self) -> Result<Vec<u8>, DbError> {
        Ok(self.0.clone())
    }
}

fn abi_value(value: OfficialDbAbiValue) -> *mut c_void {
    into_abi_handle(AbiHandleKind::OfficialDbValue, value)
}

fn abi_db_result(result: Result<OfficialDbAbiValue, DbError>) -> *mut c_void {
    abi_value(OfficialDbAbiValue::DbResult(result.map(Box::new)))
}

fn abi_boundary_error() -> *mut c_void {
    abi_db_result(Err(DbError::new(DbErrorKind::ResourceKindMismatch)))
}

fn catch_abi(operation: impl FnOnce() -> *mut c_void) -> *mut c_void {
    catch_unwind(AssertUnwindSafe(operation)).unwrap_or_else(|_| abi_boundary_error())
}

unsafe fn with_abi_value<R>(
    pointer: *mut c_void,
    operation: impl FnOnce(&OfficialDbAbiValue) -> R,
) -> Option<R> {
    unsafe { with_abi_handle_ref(pointer, AbiHandleKind::OfficialDbValue, operation).ok() }
}

unsafe fn take_abi_value(pointer: *mut c_void) -> Option<OfficialDbAbiValue> {
    unsafe { take_abi_handle(pointer, AbiHandleKind::OfficialDbValue).ok() }
}

/// Connection ABI for `reml-official-db` 0.1. Borrows the package value handles.
#[export_name = "reml_official_db_connect_v1"]
pub extern "C" fn official_db_connect_v1(url: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(secret) = with_abi_value(url, |value| match value {
            OfficialDbAbiValue::SecretText(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(options) = with_abi_value(options, |value| match value {
            OfficialDbAbiValue::ConnectOptions(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .connect(&secret, &options)
                .map(OfficialDbAbiValue::Connection),
        )
    })
}

#[export_name = "reml_official_db_pool_v1"]
pub extern "C" fn official_db_pool_v1(url: *mut c_void, options: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(secret) = with_abi_value(url, |value| match value {
            OfficialDbAbiValue::SecretText(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(options) = with_abi_value(options, |value| match value {
            OfficialDbAbiValue::PoolOptions(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .pool(&secret, &options)
                .map(OfficialDbAbiValue::Pool),
        )
    })
}

#[export_name = "reml_official_db_acquire_v1"]
pub extern "C" fn official_db_acquire_v1(pool: *mut c_void, deadline: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(pool) = with_abi_value(pool, |value| match value {
            OfficialDbAbiValue::Pool(pool) => {
                let identity = pool.resource_identity();
                Some(Pool::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(deadline) = with_abi_value(deadline, |value| match value {
            OfficialDbAbiValue::Deadline(value) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .acquire(&pool, deadline)
                .map(OfficialDbAbiValue::PooledConnection),
        )
    })
}

#[export_name = "reml_official_db_health_v1"]
pub extern "C" fn official_db_health_v1(connection: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(result) = with_abi_value(connection, |value| match value {
            OfficialDbAbiValue::Connection(connection) => Some(
                ABI_PROVIDER
                    .health(connection)
                    .map(OfficialDbAbiValue::Health),
            ),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(result)
    })
}

#[export_name = "reml_official_db_close_v1"]
pub extern "C" fn official_db_close_v1(resource: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let supported = with_abi_value(resource, |value| {
            matches!(
                value,
                OfficialDbAbiValue::Connection(_)
                    | OfficialDbAbiValue::Pool(_)
                    | OfficialDbAbiValue::PooledConnection(_)
                    | OfficialDbAbiValue::Statement(_)
                    | OfficialDbAbiValue::RowStream(_)
            )
        });
        if supported != Some(true) {
            return abi_boundary_error();
        }
        let result = match take_abi_value(resource) {
            Some(OfficialDbAbiValue::Connection(value)) => ABI_PROVIDER.close(value),
            Some(OfficialDbAbiValue::Pool(value)) => ABI_PROVIDER.close(value),
            Some(OfficialDbAbiValue::PooledConnection(value)) => ABI_PROVIDER.close(value),
            Some(OfficialDbAbiValue::Statement(value)) => ABI_PROVIDER.close(value),
            Some(OfficialDbAbiValue::RowStream(value)) => ABI_PROVIDER.close(value),
            _ => return abi_boundary_error(),
        };
        abi_db_result(result.map(|()| OfficialDbAbiValue::Unit))
    })
}

#[export_name = "reml_official_db_query_bind_v1"]
pub extern "C" fn official_db_query_bind_v1(
    statement: *mut c_void,
    name: *mut c_void,
    value: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(statement) = with_abi_value(statement, |value| match value {
            OfficialDbAbiValue::Statement(statement) => {
                let identity = statement.resource_identity();
                Some(Statement::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(name) = with_abi_value(name, |value| match value {
            OfficialDbAbiValue::Parameter(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(value) = with_abi_value(value, |value| match value {
            OfficialDbAbiValue::Encoded(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .bind(&statement, &name, &value)
                .map(OfficialDbAbiValue::Statement),
        )
    })
}

#[export_name = "reml_official_db_query_close_v1"]
pub extern "C" fn official_db_query_close_v1(rows: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(OfficialDbAbiValue::RowStream(rows)) = take_abi_value(rows) else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .close_query(rows)
                .map(|()| OfficialDbAbiValue::Unit),
        )
    })
}

#[export_name = "reml_official_db_migration_apply_v1"]
pub extern "C" fn official_db_migration_apply_v1(
    connection: *mut c_void,
    plan: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut connection) = with_abi_value(connection, |value| match value {
            OfficialDbAbiValue::Connection(connection) => {
                let identity = connection.resource_identity();
                Some(Connection::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(plan) = with_abi_value(plan, |value| match value {
            OfficialDbAbiValue::MigrationPlan(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(deadline) = with_abi_value(deadline, |value| match value {
            OfficialDbAbiValue::Deadline(Some(value)) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_value(OfficialDbAbiValue::MigrationResult(
            ABI_PROVIDER.apply_migration(&mut connection, &plan, deadline),
        ))
    })
}

#[export_name = "reml_official_db_register_driver_v1"]
pub extern "C" fn official_db_register_driver_v1(driver: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(OfficialDbAbiValue::Driver(driver)) = take_abi_value(driver) else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .register_driver(driver)
                .map(|()| OfficialDbAbiValue::Unit),
        )
    })
}

#[export_name = "reml_official_db_release_v1"]
pub extern "C" fn official_db_release_v1(connection: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(OfficialDbAbiValue::PooledConnection(connection)) = take_abi_value(connection)
        else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .release(connection)
                .map(|()| OfficialDbAbiValue::Unit),
        )
    })
}

#[export_name = "reml_official_db_query_prepare_v1"]
pub extern "C" fn official_db_query_prepare_v1(
    connection: *mut c_void,
    sql: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut session) = with_abi_value(connection, abi_session).flatten() else {
            return abi_boundary_error();
        };
        let Some(sql) = with_abi_value(sql, |value| match value {
            OfficialDbAbiValue::Text(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .prepare(&mut session, &sql)
                .map(OfficialDbAbiValue::Statement),
        )
    })
}

#[export_name = "reml_official_db_query_execute_v1"]
pub extern "C" fn official_db_query_execute_v1(
    connection: *mut c_void,
    statement: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut session) = with_abi_value(connection, abi_session).flatten() else {
            return abi_boundary_error();
        };
        let Some(statement) = with_abi_value(statement, |value| match value {
            OfficialDbAbiValue::Statement(value) => {
                let identity = value.resource_identity();
                Some(Statement::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(deadline) = with_abi_value(deadline, |value| match value {
            OfficialDbAbiValue::Deadline(value) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .execute(&mut session, &statement, deadline)
                .map(OfficialDbAbiValue::ExecuteResult),
        )
    })
}

#[export_name = "reml_official_db_query_query_v1"]
pub extern "C" fn official_db_query_query_v1(
    connection: *mut c_void,
    statement: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut session) = with_abi_value(connection, abi_session).flatten() else {
            return abi_boundary_error();
        };
        let Some(statement) = with_abi_value(statement, |value| match value {
            OfficialDbAbiValue::Statement(value) => {
                let identity = value.resource_identity();
                Some(Statement::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(options) = with_abi_value(options, |value| match value {
            OfficialDbAbiValue::QueryOptions(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .query(&mut session, &statement, &options)
                .map(OfficialDbAbiValue::RowStream),
        )
    })
}

#[export_name = "reml_official_db_query_next_v1"]
pub extern "C" fn official_db_query_next_v1(rows: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut rows) = with_abi_value(rows, |value| match value {
            OfficialDbAbiValue::RowStream(value) => {
                let identity = value.resource_identity();
                Some(RowStream::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .next(&mut rows)
                .map(OfficialDbAbiValue::OptionalRow),
        )
    })
}

#[export_name = "reml_official_db_query_get_v1"]
pub extern "C" fn official_db_query_get_v1(row: *mut c_void, column: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(row) = with_abi_value(row, |value| match value {
            OfficialDbAbiValue::Row(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(column) = with_abi_value(column, |value| match value {
            OfficialDbAbiValue::Column(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            row.bytes(&column)
                .map(|value| OfficialDbAbiValue::Decoded(value.to_vec())),
        )
    })
}

#[export_name = "reml_official_db_query_decode_v1"]
pub extern "C" fn official_db_query_decode_v1(row: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(row) = with_abi_value(row, |value| match value {
            OfficialDbAbiValue::Row(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let decoded = row
            .fields
            .first()
            .map(|(_, value)| OfficialDbAbiValue::Decoded(value.clone()))
            .ok_or_else(|| DbError::new(DbErrorKind::DecodeFailure));
        abi_db_result(decoded)
    })
}

#[export_name = "reml_official_db_transaction_begin_v1"]
pub extern "C" fn official_db_transaction_begin_v1(
    connection: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut connection) = with_abi_value(connection, |value| match value {
            OfficialDbAbiValue::Connection(value) => {
                let identity = value.resource_identity();
                Some(Connection::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(options) = with_abi_value(options, |value| match value {
            OfficialDbAbiValue::TransactionOptions(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .begin(&mut connection, &options)
                .map(OfficialDbAbiValue::Transaction),
        )
    })
}

#[export_name = "reml_official_db_transaction_commit_v1"]
pub extern "C" fn official_db_transaction_commit_v1(transaction: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(OfficialDbAbiValue::Transaction(transaction)) = take_abi_value(transaction) else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .commit(transaction)
                .map(|()| OfficialDbAbiValue::Unit),
        )
    })
}

#[export_name = "reml_official_db_transaction_rollback_v1"]
pub extern "C" fn official_db_transaction_rollback_v1(transaction: *mut c_void) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(OfficialDbAbiValue::Transaction(transaction)) = take_abi_value(transaction) else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .rollback(transaction)
                .map(|()| OfficialDbAbiValue::Unit),
        )
    })
}

#[export_name = "reml_official_db_transaction_savepoint_v1"]
pub extern "C" fn official_db_transaction_savepoint_v1(
    transaction: *mut c_void,
    name: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut transaction) = with_abi_value(transaction, |value| match value {
            OfficialDbAbiValue::Transaction(value) => {
                let identity = value.resource_identity();
                Some(Transaction::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(name) = with_abi_value(name, |value| match value {
            OfficialDbAbiValue::Text(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .savepoint(&mut transaction, &name)
                .map(OfficialDbAbiValue::Savepoint),
        )
    })
}

#[export_name = "reml_official_db_transaction_rollback_to_v1"]
pub extern "C" fn official_db_transaction_rollback_to_v1(
    transaction: *mut c_void,
    savepoint: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut transaction) = with_abi_value(transaction, |value| match value {
            OfficialDbAbiValue::Transaction(value) => {
                let identity = value.resource_identity();
                Some(Transaction::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(savepoint) = with_abi_value(savepoint, |value| match value {
            OfficialDbAbiValue::Savepoint(value) => {
                let identity = value.resource_identity();
                Some(Savepoint::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .rollback_to(&mut transaction, &savepoint)
                .map(|()| OfficialDbAbiValue::Unit),
        )
    })
}

#[export_name = "reml_official_db_transaction_with_transaction_v1"]
pub extern "C" fn official_db_transaction_with_transaction_v1(
    connection: *mut c_void,
    options: *mut c_void,
    run: *mut c_void,
) -> *mut c_void {
    catch_abi(|| unsafe {
        let Some(mut connection) = with_abi_value(connection, |value| match value {
            OfficialDbAbiValue::Connection(value) => {
                let identity = value.resource_identity();
                Some(Connection::new(identity.id, identity.provider_generation))
            }
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(options) = with_abi_value(options, |value| match value {
            OfficialDbAbiValue::TransactionOptions(value) => Some(value.clone()),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        let Some(run) = with_abi_value(run, |value| match value {
            OfficialDbAbiValue::TransactionCallback(value) => Some(*value),
            _ => None,
        })
        .flatten() else {
            return abi_boundary_error();
        };
        abi_db_result(
            ABI_PROVIDER
                .with_transaction(&mut connection, &options, run)
                .map(OfficialDbAbiValue::Decoded),
        )
    })
}

/// Exposes the P30 `std.db.migration` ABI as versioned `reml-official-db` 0.1 package symbols
/// with the original payload semantics.
#[export_name = "reml_official_db_migration_validate_migration_v1"]
pub extern "C" fn official_db_migration_validate_migration_v1(
    old: *mut c_void,
    new: *mut c_void,
) -> *mut c_void {
    crate::reml_runtime_migration_validate_migration(old, new)
}

#[export_name = "reml_official_db_migration_render_summary_v1"]
pub extern "C" fn official_db_migration_render_summary_v1(
    diff: *mut c_void,
    format: *mut c_void,
) -> crate::parse::ffi::reml_string_t {
    crate::reml_runtime_migration_render_summary(diff, format)
}

#[export_name = "reml_official_db_migration_diff_to_table_v2"]
pub extern "C" fn official_db_migration_diff_to_table_v2(diff: *mut c_void) -> *mut c_void {
    crate::reml_runtime_migration_diff_to_table(diff)
}

#[export_name = "reml_official_db_migration_verify_migration_v1"]
pub extern "C" fn official_db_migration_verify_migration_v1(
    old_data: crate::parse::ffi::reml_string_t,
    new_data: crate::parse::ffi::reml_string_t,
    schema: *mut c_void,
) -> *mut c_void {
    crate::reml_runtime_migration_verify_migration(old_data, new_data, schema)
}

#[export_name = "reml_official_db_migration_backup_before_migration_v1"]
pub extern "C" fn official_db_migration_backup_before_migration_v1(
    schema: *mut c_void,
    data: crate::parse::ffi::reml_string_t,
    backup_path: *mut c_void,
) -> *mut c_void {
    crate::reml_runtime_migration_backup_before_migration(schema, data, backup_path)
}

#[export_name = "reml_official_db_migration_rollback_migration_v1"]
pub extern "C" fn official_db_migration_rollback_migration_v1(backup: *mut c_void) -> *mut c_void {
    crate::reml_runtime_migration_rollback_migration(backup)
}

/// Releases a package ABI handle once and fails closed with zero for stale or null handles.
#[export_name = "reml_official_db_value_release_v1"]
pub extern "C" fn official_db_value_release_v1(value: *mut c_void) -> u8 {
    catch_unwind(AssertUnwindSafe(|| unsafe {
        release_abi_handle::<OfficialDbAbiValue>(value, AbiHandleKind::OfficialDbValue).is_ok()
            as u8
    }))
    .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn secret_text_is_always_redacted() {
        let secret = SecretText::new("memory:token=do-not-print");
        assert_eq!(format!("{secret:?}"), "SecretText([REDACTED])");
    }

    #[test]
    fn direct_connection_health_and_double_close_fail_closed() {
        let provider = InMemoryDbProvider::new();
        let connection = provider
            .connect(&SecretText::new("memory:test"), &ConnectOptions::default())
            .expect("connect");
        assert_eq!(provider.health(&connection), Ok(DbHealth::Healthy));
        let stale = Connection::new(connection.token().id, provider.generation);
        provider.close(connection).expect("close");
        assert_eq!(
            provider.close(stale).unwrap_err().kind,
            DbErrorKind::AlreadyClosed
        );
    }

    #[test]
    fn pool_capacity_deadline_and_release_are_deterministic() {
        let provider = InMemoryDbProvider::new();
        let pool = provider
            .pool(
                &SecretText::new("memory:pool"),
                &PoolOptions {
                    maximum_connections: 1,
                },
            )
            .expect("pool");
        let leased = provider.acquire(&pool, None).expect("acquire");
        assert_eq!(
            provider.acquire(&pool, None).unwrap_err().kind,
            DbErrorKind::PoolExhausted
        );
        provider
            .close(leased)
            .expect("release through generic close");
        let next = provider
            .acquire(&pool, Some(Instant::now() + Duration::from_secs(1)))
            .expect("reacquire");
        provider.close(next).expect("close pooled connection");
        assert_eq!(
            provider
                .acquire(&pool, Some(Instant::now()))
                .unwrap_err()
                .kind,
            DbErrorKind::DeadlineExceeded
        );
    }

    #[test]
    fn bind_is_persistent_and_row_stream_close_is_one_shot() {
        let provider = InMemoryDbProvider::new();
        let statement = provider.fixture_statement();
        let parameter = Parameter::named("user_id").expect("parameter");
        let bound = provider
            .bind(&statement, &parameter, &42_i64)
            .expect("bind");
        assert_ne!(statement.token().id, bound.token().id);
        provider.close(statement).expect("original remains live");
        provider.close(bound).expect("bound remains live");
        let rows = provider.fixture_row_stream();
        let stale = RowStream::new(rows.token().id, provider.generation);
        provider.close_query(rows).expect("close rows");
        assert_eq!(
            provider.close_query(stale).unwrap_err().kind,
            DbErrorKind::AlreadyClosed
        );
        assert_eq!(
            Parameter::named("bad-name!").unwrap_err().kind,
            DbErrorKind::InvalidParameter
        );
    }

    #[test]
    fn migration_commits_or_rolls_back_without_partial_state() {
        let provider = InMemoryDbProvider::new();
        let mut connection = provider
            .connect(
                &SecretText::new("memory:migration"),
                &ConnectOptions::default(),
            )
            .expect("connect");
        let deadline = Instant::now() + Duration::from_secs(1);
        let report = provider
            .apply_migration(
                &mut connection,
                &MigrationPlan {
                    steps: vec!["one", "two"],
                    fail_at: None,
                },
                deadline,
            )
            .expect("apply");
        assert_eq!(report.applied_steps, 2);
        assert!(report.committed);
        let failure = provider
            .apply_migration(
                &mut connection,
                &MigrationPlan {
                    steps: vec!["one", "two"],
                    fail_at: Some(1),
                },
                deadline,
            )
            .unwrap_err();
        assert_eq!(failure.failed_step, Some(1));
        assert!(failure.rolled_back);
    }

    #[test]
    fn resource_from_another_provider_is_rejected() {
        let first = InMemoryDbProvider::new();
        let second = InMemoryDbProvider::new();
        let connection = first
            .connect(
                &SecretText::new("memory:foreign"),
                &ConnectOptions::default(),
            )
            .expect("connect");
        assert_eq!(
            second.health(&connection).unwrap_err().kind,
            DbErrorKind::ForeignProvider
        );
    }

    #[test]
    fn query_pipeline_preserves_owner_graph_and_decodes_rows() {
        let provider = InMemoryDbProvider::new();
        let mut connection = provider
            .connect(&SecretText::new("memory:query"), &ConnectOptions::default())
            .expect("connect");
        let statement = provider
            .prepare(&mut connection, "select value")
            .expect("prepare");
        let statement = provider
            .bind(
                &statement,
                &Parameter::named("value").expect("parameter"),
                &42_i64,
            )
            .expect("bind");
        assert_eq!(
            provider
                .execute(&mut connection, &statement, None)
                .expect("execute")
                .rows_affected,
            1
        );
        let mut rows = provider
            .query(&mut connection, &statement, &QueryOptions::default())
            .expect("query");
        let row = provider.next(&mut rows).expect("next").expect("row");
        assert_eq!(
            provider
                .get::<String>(&row, &Column::Name("sql".into()))
                .expect("sql"),
            "select value"
        );
        assert_eq!(
            provider
                .get::<i64>(&row, &Column::Name("value".into()))
                .expect("value"),
            42
        );
        assert_eq!(provider.decode::<Row>(&row).expect("decode"), row);
        assert_eq!(provider.next(&mut rows).expect("terminal"), None);
        assert_eq!(
            provider
                .get::<String>(&row, &Column::Name("missing".into()))
                .unwrap_err()
                .kind,
            DbErrorKind::UnknownColumn
        );
    }

    #[test]
    fn execution_arguments_override_a_binding_for_one_call_and_report_missing_names() {
        let provider = InMemoryDbProvider::new();
        let mut connection = provider
            .connect(&SecretText::new("memory:args"), &ConnectOptions::default())
            .unwrap();
        let sql = "select :id, ':quoted', :id::integer, /* :comment */ :group -- :hidden";
        let statement = provider.prepare(&mut connection, sql).unwrap();
        let bound = provider
            .bind(&statement, &Parameter::named("id").unwrap(), "bound")
            .unwrap();
        let group = BTreeMap::from([("group".into(), b"staff".to_vec())]);
        assert_eq!(
            provider.execute_with_args(&mut connection, &statement, &group, None),
            Err(DbError::missing_parameter("id"))
        );
        assert_eq!(
            provider.query(&mut connection, &bound, &QueryOptions::default()),
            Err(DbError::missing_parameter("group"))
        );
        let mut first = provider
            .query_with_args(&mut connection, &bound, &group, &QueryOptions::default())
            .unwrap();
        let explicit = BTreeMap::from([
            ("group".into(), b"admins".to_vec()),
            ("id".into(), b"explicit".to_vec()),
        ]);
        let mut second = provider
            .query_with_args(&mut connection, &bound, &explicit, &QueryOptions::default())
            .unwrap();
        assert_eq!(
            provider
                .execute_with_args(&mut connection, &statement, &explicit, None)
                .unwrap()
                .rows_affected,
            1
        );
        provider.close(statement).unwrap();
        provider.close(bound).unwrap();
        for (rows, id, group) in [
            (&mut first, "bound", "staff"),
            (&mut second, "explicit", "admins"),
        ] {
            let row = provider.next(rows).unwrap().unwrap();
            for (name, expected) in [("sql", sql), ("id", id), ("group", group)] {
                assert_eq!(
                    provider
                        .get::<String>(&row, &Column::Name(name.into()))
                        .unwrap(),
                    expected
                );
            }
            assert!(provider.next(rows).unwrap().is_none());
        }
    }

    #[test]
    fn driver_registration_and_pool_release_fail_closed() {
        let provider = InMemoryDbProvider::new();
        provider
            .register_driver(Driver::new("fixture").expect("driver"))
            .expect("register");
        assert_eq!(
            provider
                .register_driver(Driver::new("fixture").expect("driver"))
                .unwrap_err()
                .kind,
            DbErrorKind::DuplicateDriver
        );
        assert_eq!(
            Driver::new("INVALID!").unwrap_err().kind,
            DbErrorKind::InvalidDriver
        );

        let pool = provider
            .pool(
                &SecretText::new("memory:release"),
                &PoolOptions {
                    maximum_connections: 1,
                },
            )
            .expect("pool");
        let lease = provider.acquire(&pool, None).expect("acquire");
        provider.release(lease).expect("release");
        let next = provider.acquire(&pool, None).expect("capacity restored");
        let stale = PooledConnection::new(next.token().id, provider.generation);
        provider.release(next).expect("release once");
        assert_eq!(
            provider.release(stale).unwrap_err().kind,
            DbErrorKind::AlreadyClosed
        );

        let closing_pool = provider
            .pool(
                &SecretText::new("memory:graceful-close"),
                &PoolOptions {
                    maximum_connections: 1,
                },
            )
            .expect("closing pool");
        let outstanding = provider
            .acquire(&closing_pool, None)
            .expect("outstanding lease");
        provider.close(closing_pool).expect("close pool");
        provider
            .release(outstanding)
            .expect("release remains valid after pool close");
    }

    #[test]
    fn versioned_package_abi_validates_handles_and_consumes_resources_once() {
        unsafe fn take_ok(pointer: *mut c_void) -> OfficialDbAbiValue {
            let value = unsafe { take_abi_value(pointer) }.expect("live ABI result");
            let OfficialDbAbiValue::DbResult(Ok(value)) = value else {
                panic!("expected successful DB result")
            };
            *value
        }

        let url = abi_value(OfficialDbAbiValue::SecretText(SecretText::new(
            "memory:abi",
        )));
        let options = abi_value(OfficialDbAbiValue::ConnectOptions(ConnectOptions::default()));
        let connected = official_db_connect_v1(url, options);
        let OfficialDbAbiValue::Connection(connection) = (unsafe { take_ok(connected) }) else {
            panic!("connection payload")
        };
        let connection = abi_value(OfficialDbAbiValue::Connection(connection));
        let health = official_db_health_v1(connection);
        assert!(matches!(
            unsafe { take_ok(health) },
            OfficialDbAbiValue::Health(DbHealth::Healthy)
        ));
        let closed = official_db_close_v1(connection);
        assert!(matches!(
            unsafe { take_ok(closed) },
            OfficialDbAbiValue::Unit
        ));
        assert_eq!(official_db_value_release_v1(connection), 0);
        assert_eq!(official_db_value_release_v1(url), 1);
        assert_eq!(official_db_value_release_v1(url), 0);
        assert_eq!(official_db_value_release_v1(options), 1);
    }

    #[test]
    fn versioned_package_abi_covers_pool_query_and_migration_matrix() {
        unsafe fn take_ok(pointer: *mut c_void) -> OfficialDbAbiValue {
            let value = unsafe { take_abi_value(pointer) }.expect("live ABI result");
            let OfficialDbAbiValue::DbResult(Ok(value)) = value else {
                panic!("expected successful DB result")
            };
            *value
        }

        let url = abi_value(OfficialDbAbiValue::SecretText(SecretText::new(
            "memory:abi-matrix",
        )));
        let pool_options = abi_value(OfficialDbAbiValue::PoolOptions(PoolOptions {
            maximum_connections: 1,
        }));
        let OfficialDbAbiValue::Pool(pool) =
            (unsafe { take_ok(official_db_pool_v1(url, pool_options)) })
        else {
            panic!("pool payload")
        };
        let pool = abi_value(OfficialDbAbiValue::Pool(pool));
        let no_deadline = abi_value(OfficialDbAbiValue::Deadline(None));
        let OfficialDbAbiValue::PooledConnection(leased) =
            (unsafe { take_ok(official_db_acquire_v1(pool, no_deadline)) })
        else {
            panic!("pooled connection payload")
        };
        assert!(matches!(
            unsafe {
                take_ok(official_db_close_v1(abi_value(
                    OfficialDbAbiValue::PooledConnection(leased),
                )))
            },
            OfficialDbAbiValue::Unit
        ));

        let statement = abi_value(OfficialDbAbiValue::Statement(
            ABI_PROVIDER.fixture_statement(),
        ));
        let parameter = abi_value(OfficialDbAbiValue::Parameter(
            Parameter::named("id").expect("parameter"),
        ));
        let encoded = abi_value(OfficialDbAbiValue::Encoded(AbiEncoded(vec![4, 2])));
        let OfficialDbAbiValue::Statement(bound) =
            (unsafe { take_ok(official_db_query_bind_v1(statement, parameter, encoded)) })
        else {
            panic!("bound statement payload")
        };
        assert!(matches!(
            unsafe {
                take_ok(official_db_close_v1(abi_value(
                    OfficialDbAbiValue::Statement(bound),
                )))
            },
            OfficialDbAbiValue::Unit
        ));
        let rows = abi_value(OfficialDbAbiValue::RowStream(
            ABI_PROVIDER.fixture_row_stream(),
        ));
        assert!(matches!(
            unsafe { take_ok(official_db_query_close_v1(rows)) },
            OfficialDbAbiValue::Unit
        ));

        let connection = ABI_PROVIDER
            .connect(
                &SecretText::new("memory:abi-migration"),
                &ConnectOptions::default(),
            )
            .expect("migration connection");
        let connection = abi_value(OfficialDbAbiValue::Connection(connection));
        let plan = abi_value(OfficialDbAbiValue::MigrationPlan(MigrationPlan {
            steps: vec![b"one".to_vec(), b"two".to_vec()],
            fail_at: None,
        }));
        let deadline = abi_value(OfficialDbAbiValue::Deadline(Some(
            Instant::now() + Duration::from_secs(1),
        )));
        let migration = official_db_migration_apply_v1(connection, plan, deadline);
        let migration = unsafe { take_abi_value(migration) }.expect("migration result");
        let OfficialDbAbiValue::MigrationResult(Ok(report)) = migration else {
            panic!("migration report")
        };
        assert_eq!(report.applied_steps, 2);
        assert!(report.committed);

        assert!(matches!(
            unsafe { take_ok(official_db_close_v1(statement)) },
            OfficialDbAbiValue::Unit
        ));
        assert!(matches!(
            unsafe { take_ok(official_db_close_v1(pool)) },
            OfficialDbAbiValue::Unit
        ));

        for handle in [
            url,
            pool_options,
            no_deadline,
            parameter,
            encoded,
            plan,
            deadline,
        ] {
            assert_eq!(official_db_value_release_v1(handle), 1);
        }
        assert!(matches!(
            unsafe { take_ok(official_db_close_v1(connection)) },
            OfficialDbAbiValue::Unit
        ));
    }

    #[test]
    fn versioned_package_abi_covers_prepare_execute_query_next_get_decode_and_release() {
        unsafe fn take_ok(pointer: *mut c_void) -> OfficialDbAbiValue {
            let value = unsafe { take_abi_value(pointer) }.expect("live ABI result");
            let OfficialDbAbiValue::DbResult(Ok(value)) = value else {
                panic!("expected successful DB result")
            };
            *value
        }

        let url = abi_value(OfficialDbAbiValue::SecretText(SecretText::new(
            "memory:abi-query",
        )));
        let options = abi_value(OfficialDbAbiValue::ConnectOptions(ConnectOptions::default()));
        let OfficialDbAbiValue::Connection(connection) =
            (unsafe { take_ok(official_db_connect_v1(url, options)) })
        else {
            panic!("connection")
        };
        let connection = abi_value(OfficialDbAbiValue::Connection(connection));
        let sql = abi_value(OfficialDbAbiValue::Text("select abi".into()));
        let OfficialDbAbiValue::Statement(statement) =
            (unsafe { take_ok(official_db_query_prepare_v1(connection, sql)) })
        else {
            panic!("statement")
        };
        let statement = abi_value(OfficialDbAbiValue::Statement(statement));
        let deadline = abi_value(OfficialDbAbiValue::Deadline(None));
        assert!(matches!(
            unsafe {
                take_ok(official_db_query_execute_v1(
                    connection, statement, deadline,
                ))
            },
            OfficialDbAbiValue::ExecuteResult(ExecuteResult { rows_affected: 1 })
        ));
        let query_options = abi_value(OfficialDbAbiValue::QueryOptions(QueryOptions::default()));
        let OfficialDbAbiValue::RowStream(rows) = (unsafe {
            take_ok(official_db_query_query_v1(
                connection,
                statement,
                query_options,
            ))
        }) else {
            panic!("rows")
        };
        let rows = abi_value(OfficialDbAbiValue::RowStream(rows));
        let OfficialDbAbiValue::OptionalRow(Some(row)) =
            (unsafe { take_ok(official_db_query_next_v1(rows)) })
        else {
            panic!("row")
        };
        let row = abi_value(OfficialDbAbiValue::Row(row));
        let column = abi_value(OfficialDbAbiValue::Column(Column::Name("sql".into())));
        assert!(matches!(
            unsafe { take_ok(official_db_query_get_v1(row, column)) },
            OfficialDbAbiValue::Decoded(value) if value == b"select abi"
        ));
        assert!(matches!(
            unsafe { take_ok(official_db_query_decode_v1(row)) },
            OfficialDbAbiValue::Decoded(value) if value == b"select abi"
        ));

        let pool_url = abi_value(OfficialDbAbiValue::SecretText(SecretText::new(
            "memory:abi-release",
        )));
        let pool_options = abi_value(OfficialDbAbiValue::PoolOptions(PoolOptions {
            maximum_connections: 1,
        }));
        let OfficialDbAbiValue::Pool(pool) =
            (unsafe { take_ok(official_db_pool_v1(pool_url, pool_options)) })
        else {
            panic!("pool")
        };
        let pool = abi_value(OfficialDbAbiValue::Pool(pool));
        let no_deadline = abi_value(OfficialDbAbiValue::Deadline(None));
        let OfficialDbAbiValue::PooledConnection(lease) =
            (unsafe { take_ok(official_db_acquire_v1(pool, no_deadline)) })
        else {
            panic!("lease")
        };
        assert!(matches!(
            unsafe {
                take_ok(official_db_release_v1(abi_value(
                    OfficialDbAbiValue::PooledConnection(lease),
                )))
            },
            OfficialDbAbiValue::Unit
        ));
    }

    #[test]
    fn transaction_owner_graph_and_savepoint_generation_fail_closed() {
        let provider = InMemoryDbProvider::new();
        let mut connection = provider
            .connect(
                &SecretText::new("memory:transaction"),
                &ConnectOptions::default(),
            )
            .expect("connect");
        let mut transaction = provider
            .begin(&mut connection, &TransactionOptions::default())
            .expect("begin");
        assert_eq!(
            provider
                .begin(&mut connection, &TransactionOptions::default())
                .unwrap_err()
                .kind,
            DbErrorKind::TransactionConflict
        );
        let stale_transaction = Transaction::new(transaction.token().id, provider.generation);
        let first = provider
            .savepoint(&mut transaction, "first")
            .expect("first savepoint");
        let second = provider
            .savepoint(&mut transaction, "second")
            .expect("second savepoint");
        let stale_second = Savepoint::new(second.token().id, provider.generation);
        provider
            .rollback_to(&mut transaction, &first)
            .expect("rollback to first");
        assert_eq!(
            provider
                .rollback_to(&mut transaction, &stale_second)
                .unwrap_err()
                .kind,
            DbErrorKind::AlreadyClosed
        );
        provider.commit(transaction).expect("commit");
        assert_eq!(
            provider.rollback(stale_transaction).unwrap_err().kind,
            DbErrorKind::AlreadyClosed
        );
        let next = provider
            .begin(&mut connection, &TransactionOptions::default())
            .expect("connection reusable after terminal transaction");
        provider.rollback(next).expect("rollback next");
    }

    #[test]
    fn with_transaction_commits_or_rolls_back_exactly_once() {
        let provider = InMemoryDbProvider::new();
        let mut connection = provider
            .connect(
                &SecretText::new("memory:callback"),
                &ConnectOptions::default(),
            )
            .expect("connect");
        let value = provider
            .with_transaction(
                &mut connection,
                &TransactionOptions::default(),
                |_transaction| Ok::<_, DbError>(42),
            )
            .expect("commit callback");
        assert_eq!(value, 42);
        let failure = provider
            .with_transaction(
                &mut connection,
                &TransactionOptions::default(),
                |_transaction| Err::<(), _>(DbError::new(DbErrorKind::InvalidQuery)),
            )
            .unwrap_err();
        assert_eq!(failure.kind, DbErrorKind::InvalidQuery);
        let panic_failure = provider
            .with_transaction(
                &mut connection,
                &TransactionOptions::default(),
                |_transaction| -> Result<(), DbError> { panic!("fixture callback panic") },
            )
            .unwrap_err();
        assert_eq!(panic_failure.kind, DbErrorKind::CallbackFailure);
        let next = provider
            .begin(&mut connection, &TransactionOptions::default())
            .expect("rollback released connection");
        provider.rollback(next).expect("final rollback");
    }
}
