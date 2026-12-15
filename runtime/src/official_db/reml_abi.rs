//! Reml の所有値とメモリ DB プロバイダーの間を変換する。

use std::ffi::c_void;
use std::ptr::null_mut;

use super::*;
use crate::{
    dec_ref, net_bytes_from_value, net_string_from_value, p50_deadline_gate, p50_record_field,
    reml_box_i64, reml_foreign_owner_new, reml_foreign_owner_payload_for, reml_get_type_tag,
    reml_result_err_payload, reml_result_ok_payload, reml_unbox_bool, reml_unbox_i64,
    runtime_box_option_string, runtime_box_string, runtime_owned_record, P50DeadlineGate,
    REML_TAG_BOOL, REML_TAG_INT, REML_TAG_STRING,
};

enum Value {
    Secret(SecretText),
    Resource(ResourceToken),
    Parameter(Parameter),
    Row(Row),
    Healthy,
}

impl DbResource for AbiSession {
    fn resource_identity(&self) -> DbResourceIdentity {
        self.session_identity()
    }
}

extern "C" fn release(payload: *mut c_void) {
    let value = unsafe { Box::from_raw(payload.cast::<Value>()) };
    if let Value::Resource(token) = *value {
        let _ = ABI_PROVIDER.close(AbiSession(token));
    }
}

fn owner(value: Value) -> *mut c_void {
    let payload = Box::into_raw(Box::new(value)).cast();
    let owner = unsafe { reml_foreign_owner_new(payload, release as *mut c_void) };
    if owner.is_null() {
        release(payload);
    }
    owner
}

fn error(kind: DbErrorKind) -> DbError {
    DbError::new(kind)
}

fn result(operation: impl FnOnce() -> Result<*mut c_void, DbError>) -> *mut c_void {
    match operation() {
        Ok(value) => unsafe { reml_result_ok_payload(value) },
        Err(error) => unsafe {
            let value = runtime_owned_record(vec![
                runtime_box_string(error.code),
                runtime_box_option_string(error.parameter.as_deref()),
            ]);
            reml_result_err_payload(value)
        },
    }
}

fn consume(pointer: *mut c_void, operation: impl FnOnce() -> Result<(), DbError>) -> *mut c_void {
    let outcome = result(|| {
        operation()?;
        Ok(unsafe { crate::runtime_config_unit_payload() })
    });
    unsafe { dec_ref(pointer) };
    outcome
}

fn value(pointer: *mut c_void) -> Result<&'static Value, DbError> {
    let payload = unsafe { reml_foreign_owner_payload_for(pointer, release as *mut c_void) };
    unsafe { payload.cast::<Value>().as_ref() }
        .ok_or_else(|| error(DbErrorKind::ResourceKindMismatch))
}

fn resource(pointer: *mut c_void) -> Result<&'static ResourceToken, DbError> {
    match value(pointer)? {
        Value::Resource(value) => Ok(value),
        _ => Err(error(DbErrorKind::ResourceKindMismatch)),
    }
}

fn resource_of(pointer: *mut c_void, kind: ResourceKind) -> Result<ResourceToken, DbError> {
    let value = resource(pointer)?;
    if value.kind != kind {
        return Err(error(DbErrorKind::ResourceKindMismatch));
    }
    Ok(*value)
}

fn text(pointer: *mut c_void, kind: DbErrorKind) -> Result<String, DbError> {
    unsafe { net_string_from_value(pointer) }.ok_or_else(|| error(kind))
}

fn option_field(options: *mut c_void, tag: u32) -> Result<*mut c_void, DbError> {
    let pointer =
        p50_record_field(options, 0, 1).ok_or_else(|| error(DbErrorKind::InvalidOptions))?;
    if pointer.is_null() || unsafe { reml_get_type_tag(pointer) } != tag {
        return Err(error(DbErrorKind::InvalidOptions));
    }
    Ok(pointer)
}

fn check_deadline(deadline: *mut c_void) -> Result<(), DbError> {
    match p50_deadline_gate(deadline) {
        P50DeadlineGate::Open => Ok(()),
        P50DeadlineGate::Expired => Err(error(DbErrorKind::DeadlineExceeded)),
        P50DeadlineGate::Invalid => Err(error(DbErrorKind::InvalidOptions)),
    }
}

fn arguments(pointer: *mut c_void) -> Result<BTreeMap<String, Vec<u8>>, DbError> {
    unsafe { crate::runtime_map_entries(pointer) }
        .ok_or_else(|| error(DbErrorKind::InvalidParameter))?
        .into_iter()
        .map(|(key, value)| {
            Ok((
                text(key, DbErrorKind::InvalidParameter)?,
                unsafe { net_bytes_from_value(value) }
                    .map_err(|_| error(DbErrorKind::EncodeFailure))?,
            ))
        })
        .collect()
}

#[export_name = "reml_official_db_secret_text_v1"]
pub extern "C" fn secret_text_v1(input: *mut c_void) -> *mut c_void {
    result(|| {
        Ok(owner(Value::Secret(SecretText::new(text(
            input,
            DbErrorKind::UnsupportedUrl,
        )?))))
    })
}

#[export_name = "reml_official_db_connect_v2"]
pub extern "C" fn connect_v2(url: *mut c_void, options: *mut c_void) -> *mut c_void {
    result(|| {
        let Value::Secret(secret) = value(url)? else {
            return Err(error(DbErrorKind::UnsupportedUrl));
        };
        let options = ConnectOptions {
            read_only: unsafe { reml_unbox_bool(option_field(options, REML_TAG_BOOL)?) },
        };
        let connection = ABI_PROVIDER.connect(secret, &options)?;
        Ok(owner(Value::Resource(connection.0)))
    })
}

#[export_name = "reml_official_db_close_v2"]
pub extern "C" fn close_v2(pointer: *mut c_void) -> *mut c_void {
    consume(pointer, || {
        ABI_PROVIDER.close(AbiSession(*resource(pointer)?))
    })
}

#[export_name = "reml_official_db_health_v2"]
pub extern "C" fn health_v2(connection: *mut c_void) -> *mut c_void {
    result(|| {
        let connection = Connection(resource_of(connection, ResourceKind::Connection)?);
        match ABI_PROVIDER.health(&connection)? {
            DbHealth::Healthy => Ok(owner(Value::Healthy)),
        }
    })
}

#[export_name = "reml_official_db_pool_v2"]
pub extern "C" fn pool_v2(url: *mut c_void, options: *mut c_void) -> *mut c_void {
    result(|| {
        let Value::Secret(secret) = value(url)? else {
            return Err(error(DbErrorKind::UnsupportedUrl));
        };
        let maximum_connections =
            usize::try_from(unsafe { reml_unbox_i64(option_field(options, REML_TAG_INT)?) })
                .map_err(|_| error(DbErrorKind::InvalidOptions))?;
        let pool = ABI_PROVIDER.pool(
            secret,
            &PoolOptions {
                maximum_connections,
            },
        )?;
        Ok(owner(Value::Resource(pool.0)))
    })
}

#[export_name = "reml_official_db_acquire_v2"]
pub extern "C" fn acquire_v2(pool: *mut c_void, deadline: *mut c_void) -> *mut c_void {
    result(|| {
        let pool = Pool(resource_of(pool, ResourceKind::Pool)?);
        check_deadline(deadline)?;
        let connection = ABI_PROVIDER.acquire(&pool, None)?;
        Ok(owner(Value::Resource(connection.0)))
    })
}

#[export_name = "reml_official_db_release_v2"]
pub extern "C" fn release_v2(connection: *mut c_void) -> *mut c_void {
    consume(connection, || {
        ABI_PROVIDER.release(PooledConnection(resource_of(
            connection,
            ResourceKind::PooledConnection,
        )?))
    })
}

#[export_name = "reml_official_db_transaction_begin_v2"]
pub extern "C" fn begin_v2(connection: *mut c_void, options: *mut c_void) -> *mut c_void {
    result(|| {
        let mut connection = Connection(resource_of(connection, ResourceKind::Connection)?);
        let read_only = unsafe { reml_unbox_bool(option_field(options, REML_TAG_BOOL)?) };
        let transaction = ABI_PROVIDER.begin(&mut connection, &TransactionOptions { read_only })?;
        Ok(owner(Value::Resource(transaction.0)))
    })
}

#[export_name = "reml_official_db_transaction_commit_v2"]
pub extern "C" fn commit_v2(transaction: *mut c_void) -> *mut c_void {
    consume(transaction, || {
        ABI_PROVIDER.commit(Transaction(resource_of(
            transaction,
            ResourceKind::Transaction,
        )?))
    })
}

#[export_name = "reml_official_db_transaction_rollback_v2"]
pub extern "C" fn rollback_v2(transaction: *mut c_void) -> *mut c_void {
    consume(transaction, || {
        ABI_PROVIDER.rollback(Transaction(resource_of(
            transaction,
            ResourceKind::Transaction,
        )?))
    })
}

#[export_name = "reml_official_db_query_parameter_v1"]
pub extern "C" fn parameter_v1(name: *mut c_void) -> *mut c_void {
    result(|| {
        Ok(owner(Value::Parameter(Parameter::named(text(
            name,
            DbErrorKind::InvalidParameter,
        )?)?)))
    })
}

#[export_name = "reml_official_db_query_prepare_v2"]
pub extern "C" fn prepare_v2(connection: *mut c_void, sql: *mut c_void) -> *mut c_void {
    result(|| {
        let mut session = AbiSession(*resource(connection)?);
        let statement =
            ABI_PROVIDER.prepare(&mut session, &text(sql, DbErrorKind::InvalidQuery)?)?;
        Ok(owner(Value::Resource(statement.0)))
    })
}

#[export_name = "reml_official_db_query_bind_v2"]
pub extern "C" fn bind_v2(
    statement: *mut c_void,
    name: *mut c_void,
    input: *mut c_void,
) -> *mut c_void {
    result(|| {
        let statement = Statement(resource_of(statement, ResourceKind::Statement)?);
        let Value::Parameter(name) = value(name)? else {
            return Err(error(DbErrorKind::InvalidParameter));
        };
        let encoded = match unsafe { reml_get_type_tag(input) } {
            REML_TAG_INT => unsafe { reml_unbox_i64(input) }.encode()?,
            REML_TAG_STRING => text(input, DbErrorKind::EncodeFailure)?.encode()?,
            _ => unsafe { net_bytes_from_value(input) }
                .map_err(|_| error(DbErrorKind::EncodeFailure))?,
        };
        let bound = ABI_PROVIDER.bind(&statement, name, &AbiEncoded(encoded))?;
        Ok(owner(Value::Resource(bound.0)))
    })
}

fn execute(
    connection: *mut c_void,
    statement: *mut c_void,
    args: &BTreeMap<String, Vec<u8>>,
    deadline: *mut c_void,
) -> Result<*mut c_void, DbError> {
    let mut session = AbiSession(*resource(connection)?);
    let statement = Statement(resource_of(statement, ResourceKind::Statement)?);
    check_deadline(deadline)?;
    let report = ABI_PROVIDER.execute_with_args(&mut session, &statement, args, None)?;
    Ok(unsafe { runtime_owned_record(vec![reml_box_i64(report.rows_affected as i64)]) })
}

#[export_name = "reml_official_db_query_execute_v2"]
pub extern "C" fn execute_v2(
    connection: *mut c_void,
    statement: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    result(|| execute(connection, statement, &BTreeMap::new(), deadline))
}

#[export_name = "reml_official_db_query_execute_with_args_v1"]
pub extern "C" fn execute_with_args_v1(
    connection: *mut c_void,
    statement: *mut c_void,
    args: *mut c_void,
    deadline: *mut c_void,
) -> *mut c_void {
    result(|| execute(connection, statement, &arguments(args)?, deadline))
}

fn query(
    connection: *mut c_void,
    statement: *mut c_void,
    args: &BTreeMap<String, Vec<u8>>,
    options: *mut c_void,
) -> Result<*mut c_void, DbError> {
    let mut session = AbiSession(*resource(connection)?);
    let statement = Statement(resource_of(statement, ResourceKind::Statement)?);
    let maximum_rows =
        usize::try_from(unsafe { reml_unbox_i64(option_field(options, REML_TAG_INT)?) })
            .map_err(|_| error(DbErrorKind::InvalidOptions))?;
    let rows = ABI_PROVIDER.query_with_args(
        &mut session,
        &statement,
        args,
        &QueryOptions { maximum_rows },
    )?;
    Ok(owner(Value::Resource(rows.0)))
}

#[export_name = "reml_official_db_query_query_v2"]
pub extern "C" fn query_v2(
    connection: *mut c_void,
    statement: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    result(|| query(connection, statement, &BTreeMap::new(), options))
}

#[export_name = "reml_official_db_query_query_with_args_v1"]
pub extern "C" fn query_with_args_v1(
    connection: *mut c_void,
    statement: *mut c_void,
    args: *mut c_void,
    options: *mut c_void,
) -> *mut c_void {
    result(|| query(connection, statement, &arguments(args)?, options))
}

#[export_name = "reml_official_db_query_next_v2"]
pub extern "C" fn next_v2(rows: *mut c_void) -> *mut c_void {
    result(|| {
        let mut rows = RowStream(resource_of(rows, ResourceKind::RowStream)?);
        Ok(ABI_PROVIDER
            .next(&mut rows)?
            .map_or(null_mut(), |row| owner(Value::Row(row))))
    })
}

#[export_name = "reml_official_db_query_close_v2"]
pub extern "C" fn close_rows_v2(rows: *mut c_void) -> *mut c_void {
    consume(rows, || {
        ABI_PROVIDER.close_query(RowStream(resource_of(rows, ResourceKind::RowStream)?))
    })
}

#[export_name = "reml_official_db_query_get_bytes_v1"]
pub extern "C" fn get_bytes_v1(row: *mut c_void, column: *mut c_void) -> *mut c_void {
    result(|| {
        let Value::Row(row) = value(row)? else {
            return Err(error(DbErrorKind::ResourceKindMismatch));
        };
        let column = Column::Name(text(column, DbErrorKind::UnknownColumn)?);
        Ok(unsafe { crate::bytes_array_abi::runtime_box_bytes_array(row.bytes(&column)?) })
    })
}
