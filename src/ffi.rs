/// FFI bridge between Rust and C++ StorageExtension
///
/// C++ code calls these `extern "C"` functions to:
/// - Fetch remote catalog metadata (quack_ffi_get_catalog, quack_ffi_catalog_*)
/// - Scan remote data (quack_ffi_scan_start, quack_ffi_scan_fetch, etc.)
/// - Register StorageExtension with DuckDB (quack_cpp_register_storage_ext)
use std::collections::VecDeque;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::sync::Mutex;

use std::sync::Arc;
use crate::client::{connect_to_server, QuackClientConnection};
use crate::message::{self, DataChunk, LogicalTypeId, QuackMessage, Value};
use crate::storage::catalog::QuackCatalog;
use crate::uri::QuackUri;

// ── Opaque catalog handle ────────────────────────────────────────────────

/// Rust-owned catalog info, exposed as an opaque pointer to C++
pub struct QuackFFICatalog {
    schemas: Vec<FFISchemaInfo>,
}

struct FFISchemaInfo {
    name: CString,
    tables: Vec<FFITableInfo>,
}

struct FFITableInfo {
    name: CString,
    columns: Vec<FFIColumnInfo>,
}

struct FFIColumnInfo {
    name: CString,
    type_name: CString,
}

// ── Opaque scan result handle ────────────────────────────────────────────

pub struct QuackScanResult {
    col_names: Vec<CString>,
    col_types: Vec<CString>,
    /// Pending data chunks from the query
    chunks: Mutex<VecDeque<DataChunk>>,
    /// Client connection for fetching more data
    client_conn: std::sync::Arc<QuackClientConnection>,
    /// Whether we need to fetch more from the server
    needs_more_fetch: bool,
    /// Result UUID for fetch requests
    result_uuid: (i64, u64),
    /// Column types for fetch requests
    col_logical_types: Vec<LogicalTypeId>,
    /// String storage kept alive between fetch calls
    _string_storage: Vec<CString>,
}

// ── Catalog FFI functions ────────────────────────────────────────────────

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_get_catalog(uri_raw: *const c_char) -> *mut QuackFFICatalog {
    if uri_raw.is_null() {
        return std::ptr::null_mut();
    }
    let uri_str = match CStr::from_ptr(uri_raw).to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };

    let uri = match QuackUri::with_ssl(uri_str, false) {
        Ok(u) => u,
        Err(_) => return std::ptr::null_mut(),
    };

    let token = match uri.token.clone() {
        Some(t) => t,
        None => return std::ptr::null_mut(),
    };

    let catalog = match QuackCatalog::connect(&uri, &token) {
        Ok(c) => c,
        Err(_) => return std::ptr::null_mut(),
    };

    // Convert to FFI representation
    let mut ffi_schemas = Vec::new();
    for schema in &catalog.schemas {
        let schema_name = match CString::new(schema.schema_name.as_str()) {
            Ok(s) => s,
            Err(_) => continue,
        };
        let mut ffi_tables = Vec::new();
        for table in &schema.tables {
            let table_name = match CString::new(table.table_name.as_str()) {
                Ok(s) => s,
                Err(_) => continue,
            };
            let mut ffi_cols = Vec::new();
            for (cn, ct) in table.column_names.iter().zip(table.column_types.iter()) {
                let col_name = match CString::new(cn.as_str()) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                let col_type = match CString::new(ct.as_str()) {
                    Ok(s) => s,
                    Err(_) => continue,
                };
                ffi_cols.push(FFIColumnInfo {
                    name: col_name,
                    type_name: col_type,
                });
            }
            ffi_tables.push(FFITableInfo {
                name: table_name,
                columns: ffi_cols,
            });
        }
        ffi_schemas.push(FFISchemaInfo {
            name: schema_name,
            tables: ffi_tables,
        });
    }

    let ffi_catalog = Box::new(QuackFFICatalog {
        schemas: ffi_schemas,
    });
    Box::into_raw(ffi_catalog)
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_free_catalog(catalog: *mut QuackFFICatalog) {
    if !catalog.is_null() {
        drop(Box::from_raw(catalog));
    }
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_catalog_schema_count(catalog: *mut QuackFFICatalog) -> i32 {
    if catalog.is_null() {
        return 0;
    }
    (*catalog).schemas.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_catalog_schema_name(
    catalog: *mut QuackFFICatalog,
    schema_idx: i32,
) -> *const c_char {
    if catalog.is_null() {
        return std::ptr::null();
    }
    let schemas = &(*catalog).schemas;
    if schema_idx < 0 || schema_idx as usize >= schemas.len() {
        return std::ptr::null();
    }
    schemas[schema_idx as usize].name.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_catalog_table_count(
    catalog: *mut QuackFFICatalog,
    schema_idx: i32,
) -> i32 {
    if catalog.is_null() {
        return 0;
    }
    let schemas = &(*catalog).schemas;
    if schema_idx < 0 || schema_idx as usize >= schemas.len() {
        return 0;
    }
    schemas[schema_idx as usize].tables.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_catalog_table_name(
    catalog: *mut QuackFFICatalog,
    schema_idx: i32,
    table_idx: i32,
) -> *const c_char {
    if catalog.is_null() {
        return std::ptr::null();
    }
    let schemas = &(*catalog).schemas;
    if schema_idx < 0 || schema_idx as usize >= schemas.len() {
        return std::ptr::null();
    }
    let tables = &schemas[schema_idx as usize].tables;
    if table_idx < 0 || table_idx as usize >= tables.len() {
        return std::ptr::null();
    }
    tables[table_idx as usize].name.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_catalog_col_count(
    catalog: *mut QuackFFICatalog,
    schema_idx: i32,
    table_idx: i32,
) -> i32 {
    if catalog.is_null() {
        return 0;
    }
    let schemas = &(*catalog).schemas;
    if schema_idx < 0 || schema_idx as usize >= schemas.len() {
        return 0;
    }
    let tables = &schemas[schema_idx as usize].tables;
    if table_idx < 0 || table_idx as usize >= tables.len() {
        return 0;
    }
    tables[table_idx as usize].columns.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_catalog_col_name(
    catalog: *mut QuackFFICatalog,
    schema_idx: i32,
    table_idx: i32,
    col_idx: i32,
) -> *const c_char {
    if catalog.is_null() {
        return std::ptr::null();
    }
    let schemas = &(*catalog).schemas;
    if schema_idx < 0 || schema_idx as usize >= schemas.len() {
        return std::ptr::null();
    }
    let tables = &schemas[schema_idx as usize].tables;
    if table_idx < 0 || table_idx as usize >= tables.len() {
        return std::ptr::null();
    }
    let columns = &tables[table_idx as usize].columns;
    if col_idx < 0 || col_idx as usize >= columns.len() {
        return std::ptr::null();
    }
    columns[col_idx as usize].name.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_catalog_col_type(
    catalog: *mut QuackFFICatalog,
    schema_idx: i32,
    table_idx: i32,
    col_idx: i32,
) -> *const c_char {
    if catalog.is_null() {
        return std::ptr::null();
    }
    let schemas = &(*catalog).schemas;
    if schema_idx < 0 || schema_idx as usize >= schemas.len() {
        return std::ptr::null();
    }
    let tables = &schemas[schema_idx as usize].tables;
    if table_idx < 0 || table_idx as usize >= tables.len() {
        return std::ptr::null();
    }
    let columns = &tables[table_idx as usize].columns;
    if col_idx < 0 || col_idx as usize >= columns.len() {
        return std::ptr::null();
    }
    columns[col_idx as usize].type_name.as_ptr()
}

// ── Scan FFI ──────────────────────────────────────────────────────────────

/// Convert a Value to its string representation for FFI
fn value_to_string(val: &Value) -> CString {
    let s = match val {
        Value::Null => "\0".to_string(), // empty string = NULL marker
        Value::Boolean(b) => if *b { "true" } else { "false" }.to_string(),
        Value::Int8(n) => n.to_string(),
        Value::Int16(n) => n.to_string(),
        Value::Int32(n) => n.to_string(),
        Value::Int64(n) => n.to_string(),
        Value::UInt8(n) => n.to_string(),
        Value::UInt16(n) => n.to_string(),
        Value::UInt32(n) => n.to_string(),
        Value::UInt64(n) => n.to_string(),
        Value::Float32(f) => f.to_string(),
        Value::Float64(f) => f.to_string(),
        Value::Varchar(s) => s.clone(),
        Value::Blob(b) => {
            // Encode blob as hex string
            let hex: Vec<String> = b.iter().map(|byte| format!("{:02x}", byte)).collect();
            hex.join("")
        }
        Value::Hugeint(hi, lo) => {
            let v = ((*hi as i128) << 64) | (*lo as i128);
            v.to_string()
        }
    };
    CString::new(s).unwrap_or_else(|_| CString::new("".to_string()).unwrap())
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_scan_start(
    uri_raw: *const c_char,
    sql_raw: *const c_char,
) -> *mut QuackScanResult {
    if uri_raw.is_null() || sql_raw.is_null() {
        return std::ptr::null_mut();
    }

    let uri_str = match CStr::from_ptr(uri_raw).to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };

    let sql = match CStr::from_ptr(sql_raw).to_str() {
        Ok(s) => s,
        Err(_) => return std::ptr::null_mut(),
    };

    // Parse URI
    let uri = match QuackUri::with_ssl(uri_str, false) {
        Ok(u) => u,
        Err(_) => return std::ptr::null_mut(),
    };

    let token = match uri.token.clone() {
        Some(t) => t,
        None => return std::ptr::null_mut(),
    };

    // Connect to remote server
    let client_conn = match connect_to_server(&uri, &token) {
        Ok(c) => c,
        Err(_) => return std::ptr::null_mut(),
    };

    // Send PREPARE request
    let req = message::make_prepare_request(&client_conn.connection_id, sql);
    let resp = match client_conn.request(&req) {
        Ok(r) => r,
        Err(_) => return std::ptr::null_mut(),
    };

    let prepare = match resp {
        QuackMessage::PrepareResponse(p) => p,
        _ => return std::ptr::null_mut(),
    };

    let col_names: Vec<CString> = prepare.result_names.iter()
        .filter_map(|n| CString::new(n.as_str()).ok())
        .collect();
    let col_types: Vec<CString> = prepare.result_types.iter()
        .filter_map(|t| CString::new(format_type(t)).ok())
        .collect();

    let initial: VecDeque<DataChunk> = prepare.chunks.into_iter().collect();

    let result = Box::new(QuackScanResult {
        col_names,
        col_types,
        chunks: Mutex::new(initial),
        client_conn,
        needs_more_fetch: prepare.needs_more_fetch,
        result_uuid: prepare.result_uuid,
        col_logical_types: prepare.result_types,
        _string_storage: Vec::new(),
    });

    Box::into_raw(result)
}

/// Format LogicalTypeId to DuckDB SQL type string
fn format_type(t: &LogicalTypeId) -> String {
    match t {
        LogicalTypeId::Boolean => "BOOLEAN".to_string(),
        LogicalTypeId::Tinyint => "TINYINT".to_string(),
        LogicalTypeId::Smallint => "SMALLINT".to_string(),
        LogicalTypeId::Integer => "INTEGER".to_string(),
        LogicalTypeId::Bigint => "BIGINT".to_string(),
        LogicalTypeId::Utinyint => "UTINYINT".to_string(),
        LogicalTypeId::Usmallint => "USMALLINT".to_string(),
        LogicalTypeId::Uinteger => "UINTEGER".to_string(),
        LogicalTypeId::Ubigint => "UBIGINT".to_string(),
        LogicalTypeId::Float => "FLOAT".to_string(),
        LogicalTypeId::Double => "DOUBLE".to_string(),
        LogicalTypeId::Varchar => "VARCHAR".to_string(),
        LogicalTypeId::Blob => "BLOB".to_string(),
        LogicalTypeId::Timestamp => "TIMESTAMP".to_string(),
        LogicalTypeId::TimestampS => "TIMESTAMP_S".to_string(),
        LogicalTypeId::TimestampMs => "TIMESTAMP_MS".to_string(),
        LogicalTypeId::TimestampNs => "TIMESTAMP_NS".to_string(),
        LogicalTypeId::Date => "DATE".to_string(),
        LogicalTypeId::Time => "TIME".to_string(),
        LogicalTypeId::Hugeint => "HUGEINT".to_string(),
        _ => "VARCHAR".to_string(), // fallback to varchar
    }
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_scan_col_count(result: *mut QuackScanResult) -> i32 {
    if result.is_null() {
        return 0;
    }
    (*result).col_names.len() as i32
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_scan_col_name(
    result: *mut QuackScanResult,
    col_idx: i32,
) -> *const c_char {
    if result.is_null() {
        return std::ptr::null();
    }
    let names = &(*result).col_names;
    if col_idx < 0 || col_idx as usize >= names.len() {
        return std::ptr::null();
    }
    names[col_idx as usize].as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_scan_col_type(
    result: *mut QuackScanResult,
    col_idx: i32,
) -> *const c_char {
    if result.is_null() {
        return std::ptr::null();
    }
    let types = &(*result).col_types;
    if col_idx < 0 || col_idx as usize >= types.len() {
        return std::ptr::null();
    }
    types[col_idx as usize].as_ptr()
}

/// Fetch next chunk of rows. Returns row count (0 = done).
/// String values are written to out_values[row * col_count + col].
/// The returned pointers are owned by the QuackScanResult and remain valid
/// until the next call to quack_ffi_scan_fetch or quack_ffi_scan_free.
#[no_mangle]
pub unsafe extern "C" fn quack_ffi_scan_fetch(
    result: *mut QuackScanResult,
    max_rows: i32,
    out_values: *mut *mut c_char,
    _out_ownerships: *mut i32,
) -> i32 {
    if result.is_null() || out_values.is_null() {
        return 0;
    }

    let scan = &mut *result;

    // Try to get a chunk from the pending queue
    let chunk = {
        let mut chunks = scan.chunks.lock().unwrap();
        if chunks.is_empty() {
            // Try to fetch more from server
            if scan.needs_more_fetch {
                let req = message::make_fetch_request(
                    &scan.client_conn.connection_id,
                    scan.result_uuid,
                );
                match scan.client_conn.request_with_types(&req, &scan.col_logical_types) {
                    Ok(QuackMessage::FetchResponse(fr)) => {
                        if fr.chunks.is_empty() {
                            return 0;
                        }
                        for c in fr.chunks {
                            chunks.push_back(c);
                        }
                    }
                    _ => return 0,
                }
            } else {
                return 0;
            }
        }
        chunks.pop_front()
    };

    let chunk = match chunk {
        Some(c) => c,
        None => return 0,
    };

    let row_count = chunk.row_count.min(max_rows as usize);
    if row_count == 0 {
        return 0;
    }

    let col_count = chunk.columns.len();

    // Convert values to CStrings and store them
    // We need to keep them alive until the next fetch call
    // Use a thread-local or store in the result struct
    let mut string_storage: Vec<CString> = Vec::with_capacity(row_count * col_count);

    for row in 0..row_count {
        for col in 0..col_count {
            let val = if col < chunk.columns.len() {
                chunk.columns[col].get(row).cloned().unwrap_or(Value::Null)
            } else {
                Value::Null
            };
            let cstr = value_to_string(&val);
            string_storage.push(cstr);
        }
    }

    // Write pointers to out_values
    for (i, cstr) in string_storage.iter().enumerate() {
        *out_values.add(i) = cstr.as_ptr() as *mut c_char;
    }

    // Store string_storage in the result to keep them alive
    // We use a simple approach: store as a Vec<CString> that gets replaced each call
    scan._string_storage = string_storage;

    row_count as i32
}

#[no_mangle]
pub unsafe extern "C" fn quack_ffi_scan_free(result: *mut QuackScanResult) {
    if !result.is_null() {
        drop(Box::from_raw(result));
    }
}

// ── C++ function declarations (implemented in quack_register.cpp) ────────

extern "C" {
    /// Register the "quack" StorageExtension with DuckDB.
    /// db_ptr is a duckdb_database pointer (DuckDB* in C++).
    pub fn quack_cpp_register_storage_ext(
        db_ptr: *mut std::ffi::c_void,
        ext_name: *const std::os::raw::c_char,
    ) -> i32;
}
