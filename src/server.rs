/// QuackServer — 对应 C++ quack_server.cpp + quack_http_server.cpp
///
/// 用 axum 实现 HTTP 服务，监听 POST /quack 端点
/// 用 DuckDB C API 在服务端执行查询（避免 duckdb-rs 的 RefCell 线程限制）
use std::{
    ffi::CStr,
    sync::{Arc, Mutex},
    thread,
};

use tokio::{runtime::Runtime, sync::oneshot};
use uuid::Uuid;

use crate::{
    message::{
        self, DataChunk, FetchResponseMessage, LogicalTypeId, PrepareResponseMessage,
        QuackMessage, Value,
    },
    uri::QuackUri,
};

pub const QUACK_VERSION: u64 = 1;

// ── 服务端连接（单线程模型 + C API）─────────────────────────────

enum ConnCommand {
    ExecuteQuery(String, std::sync::mpsc::Sender<ConnResponse>),
    AppendChunk(String, String, DataChunk, Vec<LogicalTypeId>, std::sync::mpsc::Sender<ConnResponse>),
    Disconnect,
}

enum ConnResponse {
    QueryResult(Vec<LogicalTypeId>, Vec<String>, Vec<DataChunk>),
    AppendResult(Result<(), String>),
    Error(String),
}

struct ConnThread {
    sender: std::sync::mpsc::Sender<ConnCommand>,
    _handle: thread::JoinHandle<()>,
}

pub struct QuackConnection {
    pub session_id: String,
    thread: Mutex<Option<ConnThread>>,
    /// 上次 PREPARE 的查询结果（流式分批）
    pending_rows: Mutex<Option<PendingResult>>,
}

#[allow(dead_code)]
struct PendingResult {
    chunks: Vec<DataChunk>,
    col_types: Vec<LogicalTypeId>,
    col_names: Vec<String>,
}

impl QuackConnection {
    /// 创建新连接：从全局连接池取出预创建的 duckdb_connection，交给专属线程使用
    fn new(session_id: String) -> Result<Self, String> {
        let conn_ptr = crate::CONN_POOL.lock().unwrap()
            .pop()
            .ok_or("No available connection in pool")?;

        let (tx, rx) = std::sync::mpsc::channel::<ConnCommand>();

        let _handle = thread::spawn(move || {
            let conn = conn_ptr as duckdb::ffi::duckdb_connection;
            conn_thread_loop_capi(conn, rx);
            // 归还连接到全局池，而非断开（避免池耗尽）
            {
                let mut pool = crate::CONN_POOL.lock().unwrap();
                pool.push(conn as usize);
            }
        });

        Ok(Self {
            session_id,
            thread: Mutex::new(Some(ConnThread {
                sender: tx,
                _handle,
            })),
            pending_rows: Mutex::new(None),
        })
    }

    fn execute_query(&self, sql: &str) -> Result<QueryResult, String> {
        let thread_opt = self.thread.lock().unwrap();
        let thread = thread_opt.as_ref().ok_or("Connection thread not available")?;
        let (resp_tx, resp_rx) = std::sync::mpsc::channel();
        thread.sender.send(ConnCommand::ExecuteQuery(sql.to_string(), resp_tx))
            .map_err(|e| format!("Failed to send command: {}", e))?;
        drop(thread_opt);
        match resp_rx.recv() {
            Ok(ConnResponse::QueryResult(types, names, chunks)) => Ok((types, names, chunks)),
            Ok(ConnResponse::Error(e)) => Err(e),
            Ok(_) => Err("Unexpected response type".to_string()),
            Err(e) => Err(format!("Failed to receive response: {}", e)),
        }
    }

    fn execute_append(
        &self,
        schema: &str,
        table: &str,
        chunk: &DataChunk,
        col_types: &[LogicalTypeId],
    ) -> Result<(), String> {
        let thread_opt = self.thread.lock().unwrap();
        let thread = thread_opt.as_ref().ok_or("Connection thread not available")?;
        let (resp_tx, resp_rx) = std::sync::mpsc::channel();
        thread
            .sender
            .send(ConnCommand::AppendChunk(
                schema.to_string(),
                table.to_string(),
                chunk.clone(),
                col_types.to_vec(),
                resp_tx,
            ))
            .map_err(|e| format!("Failed to send command: {}", e))?;
        drop(thread_opt);
        match resp_rx.recv() {
            Ok(ConnResponse::AppendResult(result)) => result,
            Ok(ConnResponse::Error(e)) => Err(e),
            Ok(_) => Err("Unexpected response type".to_string()),
            Err(e) => Err(format!("Failed to receive response: {}", e)),
        }
    }
}

// ── 连接线程主循环（C API 版）────────────────────────────────────

fn conn_thread_loop_capi(
    conn: duckdb::ffi::duckdb_connection,
    rx: std::sync::mpsc::Receiver<ConnCommand>,
) {
    while let Ok(cmd) = rx.recv() {
        match cmd {
            ConnCommand::ExecuteQuery(sql, sender) => {
                let resp = match execute_query_capi(conn, &sql) {
                    Ok((types, names, chunks)) => {
                        ConnResponse::QueryResult(types, names, chunks)
                    }
                    Err(e) => ConnResponse::Error(e),
                };
                let _ = sender.send(resp);
            }
            ConnCommand::AppendChunk(schema, table, chunk, col_types, sender) => {
                let resp = match append_chunk_capi(conn, &schema, &table, &chunk, &col_types) {
                    Ok(()) => ConnResponse::AppendResult(Ok(())),
                    Err(e) => ConnResponse::AppendResult(Err(e)),
                };
                let _ = sender.send(resp);
            }
            ConnCommand::Disconnect => break,
        }
    }
}

// ── 服务端状态 ────────────────────────────────────────────────

pub struct QuackServerState {
    pub uri: QuackUri,
    pub token: String,
    /// session_id -> connection
    connections: dashmap::DashMap<String, Arc<QuackConnection>>,
}

impl QuackServerState {
    pub fn new(uri: QuackUri, token: String) -> Self {
        Self {
            uri,
            token,
            connections: dashmap::DashMap::new(),
        }
    }

    pub fn create_connection(&self, session_id: &str) -> Result<Arc<QuackConnection>, String> {
        let qconn = Arc::new(QuackConnection::new(session_id.to_string())?);
        self.connections.insert(session_id.to_string(), Arc::clone(&qconn));
        Ok(qconn)
    }

    pub fn get_connection(&self, session_id: &str) -> Option<Arc<QuackConnection>> {
        self.connections.get(session_id).map(|e| Arc::clone(&*e))
    }

    pub fn disconnect(&self, session_id: &str) -> bool {
        self.connections.remove(session_id).is_some()
    }

    pub fn connection_count(&self) -> usize {
        self.connections.len()
    }

    pub fn generate_session_id() -> String {
        Uuid::new_v4().to_string().replace('-', "")
    }

    pub fn validate_token(token: &str) -> Result<(), String> {
        if token.len() < 4 {
            return Err("Quack server token must be at least 4 characters long".to_string());
        }
        Ok(())
    }
}

// ── 消息处理核心 ──────────────────────────────────────────────

const MAX_CHUNKS_PER_BATCH: usize = 12;

pub fn handle_message(state: &Arc<QuackServerState>, request_bytes: &[u8]) -> Vec<u8> {
    let msg = match message::decode_message(request_bytes) {
        Ok(m) => m,
        Err(e) => {
            return message::encode_message(&message::make_error(format!(
                "Failed to decode message: {}",
                e
            )));
        }
    };
    let response = handle_message_internal(state, msg);
    message::encode_message(&response)
}

fn timing_safe_equal(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut result: u8 = 0;
    for (x, y) in a.bytes().zip(b.bytes()) {
        result |= x ^ y;
    }
    result == 0
}

fn handle_message_internal(
    state: &Arc<QuackServerState>,
    msg: QuackMessage,
) -> QuackMessage {
    match msg {
        // ── CONNECTION_REQUEST ───────────────────────────────────
        QuackMessage::ConnectionRequest(req) => {
            if req.min_supported_quack_version > QUACK_VERSION {
                return message::make_error(
                    "Unsupported Quack version - server only supports version 1",
                );
            }
            if !timing_safe_equal(&req.auth_string, &state.token) {
                return message::make_error("Authentication failed");
            }
            let session_id = QuackServerState::generate_session_id();
            match state.create_connection(&session_id) {
                Ok(_) => QuackMessage::ConnectionResponse(message::ConnectionResponseMessage {
                    connection_id: session_id,
                    server_duckdb_version: "1.0.0".to_string(),
                    server_platform: std::env::consts::OS.to_string(),
                    quack_version: QUACK_VERSION,
                }),
                Err(e) => message::make_error(e),
            }
        }

        // ── DISCONNECT_MESSAGE ───────────────────────────────────
        QuackMessage::Disconnect(req) => {
            if state.disconnect(&req.connection_id) {
                message::make_success()
            } else {
                message::make_error("Connection does not exist / already disconnected")
            }
        }

        // ── PREPARE_REQUEST ──────────────────────────────────────
        QuackMessage::PrepareRequest(req) => {
            let qconn = match state.get_connection(&req.connection_id) {
                Some(c) => c,
                None => return message::make_error("Invalid connection id"),
            };

            let (col_types, col_names, all_chunks) = match qconn.execute_query(&req.sql_query) {
                Ok(r) => r,
                Err(e) => return message::make_error(e),
            };

            let uuid_raw = Uuid::new_v4();
            let bytes = uuid_raw.as_bytes();
            let hi = i64::from_le_bytes(bytes[0..8].try_into().unwrap());
            let lo = u64::from_le_bytes(bytes[8..16].try_into().unwrap());

            let (first_batch, remaining) = if all_chunks.len() <= MAX_CHUNKS_PER_BATCH {
                (all_chunks, Vec::new())
            } else {
                let rest = all_chunks[MAX_CHUNKS_PER_BATCH..].to_vec();
                let first = all_chunks[..MAX_CHUNKS_PER_BATCH].to_vec();
                (first, rest)
            };
            let needs_more = !remaining.is_empty();

            *qconn.pending_rows.lock().unwrap() = Some(PendingResult {
                chunks: remaining,
                col_types: col_types.clone(),
                col_names: col_names.clone(),
            });

            QuackMessage::PrepareResponse(PrepareResponseMessage {
                result_types: col_types,
                result_names: col_names,
                needs_more_fetch: needs_more,
                chunks: first_batch,
                result_uuid: (hi, lo),
            })
        }

        // ── FETCH_REQUEST ────────────────────────────────────────
        QuackMessage::FetchRequest(req) => {
            let qconn = match state.get_connection(&req.connection_id) {
                Some(c) => c,
                None => return message::make_error("Invalid connection id"),
            };

            let mut pending = qconn.pending_rows.lock().unwrap();
            match pending.as_mut() {
                None => QuackMessage::FetchResponse(FetchResponseMessage {
                    chunks: Vec::new(),
                    batch_index: None,
                }),
                Some(p) => {
                    if p.chunks.is_empty() {
                        QuackMessage::FetchResponse(FetchResponseMessage {
                            chunks: Vec::new(),
                            batch_index: None,
                        })
                    } else {
                        let batch = if p.chunks.len() <= MAX_CHUNKS_PER_BATCH {
                            std::mem::take(&mut p.chunks)
                        } else {
                            let b = p.chunks[..MAX_CHUNKS_PER_BATCH].to_vec();
                            p.chunks = p.chunks[MAX_CHUNKS_PER_BATCH..].to_vec();
                            b
                        };
                        QuackMessage::FetchResponse(FetchResponseMessage {
                            chunks: batch,
                            batch_index: None,
                        })
                    }
                }
            }
        }

        // ── APPEND_REQUEST ───────────────────────────────────────
        QuackMessage::AppendRequest(req) => {
            let qconn = match state.get_connection(&req.connection_id) {
                Some(c) => c,
                None => return message::make_error("Invalid connection id"),
            };
            match qconn.execute_append(
                &req.schema_name,
                &req.table_name,
                &req.chunk,
                &req.col_types,
            ) {
                Ok(_) => message::make_success(),
                Err(e) => message::make_error(e),
            }
        }

        _ => message::make_error("Unsupported message type for server"),
    }
}

// ══════════════════════════════════════════════════════════════
// C API 查询执行
// ══════════════════════════════════════════════════════════════

type QueryResult = (Vec<LogicalTypeId>, Vec<String>, Vec<DataChunk>);

/// 用 DuckDB C API 执行查询，返回 (列类型, 列名, DataChunks)
fn execute_query_capi(
    conn: duckdb::ffi::duckdb_connection,
    sql: &str,
) -> Result<QueryResult, String> {
    use duckdb::ffi as ffi;

    let c_sql = std::ffi::CString::new(sql).map_err(|e| format!("Invalid SQL: {}", e))?;
    let mut result: ffi::duckdb_result = unsafe { std::mem::zeroed() };

    let rc = unsafe { ffi::duckdb_query(conn, c_sql.as_ptr(), &mut result) };
    if rc != ffi::DuckDBSuccess {
        let err_msg = unsafe {
            let err_ptr = ffi::duckdb_result_error(&mut result);
            if err_ptr.is_null() {
                "Query execution failed".to_string()
            } else {
                let s = CStr::from_ptr(err_ptr).to_string_lossy().into_owned();
                ffi::duckdb_destroy_result(&mut result);
                s
            }
        };
        return Err(err_msg);
    }

    let col_count = unsafe { ffi::duckdb_column_count(&mut result) } as usize;
    if col_count == 0 {
        unsafe { ffi::duckdb_destroy_result(&mut result) };
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }

    // 获取列名
    let col_names: Vec<String> = (0..col_count)
        .map(|i| {
            unsafe {
                let name_ptr = ffi::duckdb_column_name(&mut result, i as ffi::idx_t);
                if name_ptr.is_null() {
                    format!("col_{}", i)
                } else {
                    CStr::from_ptr(name_ptr).to_string_lossy().into_owned()
                }
            }
        })
        .collect();

    // 获取列类型
    let col_types: Vec<LogicalTypeId> = (0..col_count)
        .map(|i| {
            let duckdb_type = unsafe { ffi::duckdb_column_type(&mut result, i as ffi::idx_t) };
            duckdb_type_to_logical_type(duckdb_type)
        })
        .collect();

    let row_count = unsafe { ffi::duckdb_row_count(&mut result) } as usize;

    // 将结果转换为 DataChunks
    const CHUNK_SIZE: usize = 2048;
    let mut chunks: Vec<DataChunk> = Vec::new();
    let mut current_chunk = DataChunk::new(col_count);
    let mut current_row = 0;

    for row in 0..row_count {
        for (col, col_vec) in current_chunk.columns.iter_mut().enumerate() {
            let val = read_value_capi(&mut result, col, row, &col_types[col]);
            col_vec.push(val);
        }
        current_chunk.row_count += 1;
        current_row += 1;

        if current_row >= CHUNK_SIZE {
            chunks.push(std::mem::replace(&mut current_chunk, DataChunk::new(col_count)));
            current_row = 0;
        }
    }

    if current_chunk.row_count > 0 {
        chunks.push(current_chunk);
    }

    unsafe { ffi::duckdb_destroy_result(&mut result) };
    Ok((col_types, col_names, chunks))
}

/// 将 duckdb_type (C API) 映射到 LogicalTypeId (quack 协议)
fn duckdb_type_to_logical_type(dt: duckdb::ffi::duckdb_type) -> LogicalTypeId {
    use duckdb::ffi as ffi;
    match dt {
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_BOOLEAN => LogicalTypeId::Boolean,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_TINYINT => LogicalTypeId::Tinyint,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_SMALLINT => LogicalTypeId::Smallint,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_INTEGER => LogicalTypeId::Integer,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_BIGINT => LogicalTypeId::Bigint,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_UTINYINT => LogicalTypeId::Utinyint,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_USMALLINT => LogicalTypeId::Usmallint,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_UINTEGER => LogicalTypeId::Uinteger,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_UBIGINT => LogicalTypeId::Ubigint,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_FLOAT => LogicalTypeId::Float,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_DOUBLE => LogicalTypeId::Double,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_VARCHAR => LogicalTypeId::Varchar,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_BLOB => LogicalTypeId::Blob,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_TIMESTAMP => LogicalTypeId::Timestamp,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_DATE => LogicalTypeId::Date,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_TIME => LogicalTypeId::Time,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_INTERVAL => LogicalTypeId::Interval,
        ffi::DUCKDB_TYPE_DUCKDB_TYPE_HUGEINT => LogicalTypeId::Bigint,
        _ => LogicalTypeId::Varchar,
    }
}

/// 从 duckdb_result 中读取一个值
fn read_value_capi(
    result: &mut duckdb::ffi::duckdb_result,
    col: usize,
    row: usize,
    col_type: &LogicalTypeId,
) -> Value {
    use duckdb::ffi as ffi;

    let col_idx = col as ffi::idx_t;
    let row_idx = row as ffi::idx_t;

    // 检查是否为 NULL
    let is_null = unsafe { ffi::duckdb_value_is_null(result, col_idx, row_idx) };
    if is_null {
        return Value::Null;
    }

    match col_type {
        LogicalTypeId::Boolean => {
            let v = unsafe { ffi::duckdb_value_boolean(result, col_idx, row_idx) };
            Value::Boolean(v)
        }
        LogicalTypeId::Tinyint => {
            let v = unsafe { ffi::duckdb_value_int8(result, col_idx, row_idx) };
            Value::Int8(v)
        }
        LogicalTypeId::Smallint => {
            let v = unsafe { ffi::duckdb_value_int16(result, col_idx, row_idx) };
            Value::Int16(v)
        }
        LogicalTypeId::Integer => {
            let v = unsafe { ffi::duckdb_value_int32(result, col_idx, row_idx) };
            Value::Int32(v)
        }
        LogicalTypeId::Bigint => {
            let v = unsafe { ffi::duckdb_value_int64(result, col_idx, row_idx) };
            Value::Int64(v)
        }
        LogicalTypeId::Utinyint => {
            let v = unsafe { ffi::duckdb_value_uint8(result, col_idx, row_idx) };
            Value::UInt8(v)
        }
        LogicalTypeId::Usmallint => {
            let v = unsafe { ffi::duckdb_value_uint16(result, col_idx, row_idx) };
            Value::UInt16(v)
        }
        LogicalTypeId::Uinteger => {
            let v = unsafe { ffi::duckdb_value_uint32(result, col_idx, row_idx) };
            Value::UInt32(v)
        }
        LogicalTypeId::Ubigint => {
            let v = unsafe { ffi::duckdb_value_uint64(result, col_idx, row_idx) };
            Value::UInt64(v)
        }
        LogicalTypeId::Float => {
            let v = unsafe { ffi::duckdb_value_float(result, col_idx, row_idx) };
            Value::Float32(v)
        }
        LogicalTypeId::Double => {
            let v = unsafe { ffi::duckdb_value_double(result, col_idx, row_idx) };
            Value::Float64(v)
        }
        LogicalTypeId::Varchar => {
            unsafe {
                let ptr = ffi::duckdb_value_varchar(result, col_idx, row_idx);
                if ptr.is_null() {
                    Value::Varchar(String::new())
                } else {
                    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                    ffi::duckdb_free(ptr as *mut std::ffi::c_void);
                    Value::Varchar(s)
                }
            }
        }
        LogicalTypeId::Blob => {
            unsafe {
                let blob = ffi::duckdb_value_blob(result, col_idx, row_idx);
                let data = std::slice::from_raw_parts(blob.data as *const u8, blob.size as usize);
                let v = Value::Blob(data.to_vec());
                ffi::duckdb_free(blob.data as *mut std::ffi::c_void);
                v
            }
        }
        LogicalTypeId::Timestamp => {
            let v = unsafe { ffi::duckdb_value_int64(result, col_idx, row_idx) };
            Value::Int64(v)
        }
        LogicalTypeId::Date => {
            let v = unsafe { ffi::duckdb_value_int32(result, col_idx, row_idx) };
            Value::Int32(v)
        }
        LogicalTypeId::Time => {
            let v = unsafe { ffi::duckdb_value_int64(result, col_idx, row_idx) };
            Value::Int64(v)
        }
        LogicalTypeId::Interval => {
            // Interval 是复合类型，退化为字符串
            unsafe {
                let ptr = ffi::duckdb_value_varchar(result, col_idx, row_idx);
                if ptr.is_null() {
                    Value::Varchar(String::new())
                } else {
                    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                    ffi::duckdb_free(ptr as *mut std::ffi::c_void);
                    Value::Varchar(s)
                }
            }
        }
        _ => {
            // 未知类型，用字符串表示
            unsafe {
                let ptr = ffi::duckdb_value_varchar(result, col_idx, row_idx);
                if ptr.is_null() {
                    Value::Varchar(String::new())
                } else {
                    let s = CStr::from_ptr(ptr).to_string_lossy().into_owned();
                    ffi::duckdb_free(ptr as *mut std::ffi::c_void);
                    Value::Varchar(s)
                }
            }
        }
    }
}

/// 用 C API 执行 INSERT（Appender 模式）
fn append_chunk_capi(
    conn: duckdb::ffi::duckdb_connection,
    schema: &str,
    table: &str,
    chunk: &DataChunk,
    col_types: &[LogicalTypeId],
) -> Result<(), String> {
    use duckdb::ffi as ffi;

    if chunk.row_count == 0 {
        return Ok(());
    }

    let col_count = col_types.len();
    let placeholders: Vec<&str> = (0..col_count).map(|_| "?").collect();
    let sql = format!(
        "INSERT INTO \"{}\".\"{}\" VALUES ({})",
        schema,
        table,
        placeholders.join(", ")
    );

    let c_sql = std::ffi::CString::new(sql.clone()).map_err(|e| format!("Invalid SQL: {}", e))?;

    let mut stmt: ffi::duckdb_prepared_statement = std::ptr::null_mut();
    let rc = unsafe { ffi::duckdb_prepare(conn, c_sql.as_ptr(), &mut stmt) };
    if rc != ffi::DuckDBSuccess {
        let err_msg = unsafe {
            let err_ptr = ffi::duckdb_prepare_error(stmt);
            if err_ptr.is_null() {
                "Prepare failed".to_string()
            } else {
                CStr::from_ptr(err_ptr).to_string_lossy().into_owned()
            }
        };
        unsafe { ffi::duckdb_destroy_prepare(&mut stmt) };
        return Err(err_msg);
    }

    for row in 0..chunk.row_count {
        // 绑定参数
        for (col, val) in chunk.columns.iter().enumerate() {
            let v = val.get(row).unwrap_or(&Value::Null);
            let param_idx = (col + 1) as ffi::idx_t; // DuckDB 参数从 1 开始
            let bind_rc = bind_value_capi(stmt, param_idx, v);
            if bind_rc != ffi::DuckDBSuccess {
                unsafe { ffi::duckdb_destroy_prepare(&mut stmt) };
                return Err(format!("Failed to bind parameter {} for row {}", col, row));
            }
        }

        // 执行
        let mut result: ffi::duckdb_result = unsafe { std::mem::zeroed() };
        let exec_rc = unsafe { ffi::duckdb_execute_prepared(stmt, &mut result) };
        unsafe { ffi::duckdb_destroy_result(&mut result) };

        if exec_rc != ffi::DuckDBSuccess {
            unsafe { ffi::duckdb_destroy_prepare(&mut stmt) };
            return Err(format!("Failed to execute INSERT for row {}", row));
        }

        // 清除绑定以供下一行使用（DuckDB 会自动覆盖绑定值）
    }

    unsafe { ffi::duckdb_destroy_prepare(&mut stmt) };
    Ok(())
}

/// 绑定单个值到 prepared statement
fn bind_value_capi(
    stmt: duckdb::ffi::duckdb_prepared_statement,
    param_idx: duckdb::ffi::idx_t,
    val: &Value,
) -> duckdb::ffi::duckdb_state {
    use duckdb::ffi as ffi;

    match val {
        Value::Null => unsafe { ffi::duckdb_bind_null(stmt, param_idx) },
        Value::Boolean(b) => unsafe { ffi::duckdb_bind_boolean(stmt, param_idx, *b) },
        Value::Int8(n) => unsafe { ffi::duckdb_bind_int8(stmt, param_idx, *n) },
        Value::Int16(n) => unsafe { ffi::duckdb_bind_int16(stmt, param_idx, *n) },
        Value::Int32(n) => unsafe { ffi::duckdb_bind_int32(stmt, param_idx, *n) },
        Value::Int64(n) => unsafe { ffi::duckdb_bind_int64(stmt, param_idx, *n) },
        Value::UInt8(n) => unsafe { ffi::duckdb_bind_uint8(stmt, param_idx, *n) },
        Value::UInt16(n) => unsafe { ffi::duckdb_bind_uint16(stmt, param_idx, *n) },
        Value::UInt32(n) => unsafe { ffi::duckdb_bind_uint32(stmt, param_idx, *n) },
        Value::UInt64(n) => unsafe { ffi::duckdb_bind_uint64(stmt, param_idx, *n) },
        Value::Float32(f) => unsafe { ffi::duckdb_bind_float(stmt, param_idx, *f) },
        Value::Float64(f) => unsafe { ffi::duckdb_bind_double(stmt, param_idx, *f) },
        Value::Varchar(s) => {
            let c_s = std::ffi::CString::new(s.clone()).unwrap();
            unsafe { ffi::duckdb_bind_varchar(stmt, param_idx, c_s.as_ptr()) }
        }
        Value::Blob(b) => {
            unsafe { ffi::duckdb_bind_blob(stmt, param_idx, b.as_ptr() as *const std::ffi::c_void, b.len() as u64) }
        }
        Value::Hugeint(hi, _lo) => unsafe { ffi::duckdb_bind_int64(stmt, param_idx, *hi) },
    }
}

// ══════════════════════════════════════════════════════════════
// HTTP 服务器（axum）
// ══════════════════════════════════════════════════════════════

pub struct HttpQuackServer {
    pub state: Arc<QuackServerState>,
    shutdown_tx: Mutex<Option<oneshot::Sender<()>>>,
    server_thread: Mutex<Option<thread::JoinHandle<()>>>,
}

impl HttpQuackServer {
    pub fn new(uri: QuackUri, token: String) -> Result<Arc<Self>, String> {
        QuackServerState::validate_token(&token)?;

        let state = Arc::new(QuackServerState::new(uri.clone(), token));
        let server = Arc::new(HttpQuackServer {
            state: Arc::clone(&state),
            shutdown_tx: Mutex::new(None),
            server_thread: Mutex::new(None),
        });

        server.start_listening(uri)?;
        Ok(server)
    }

    fn start_listening(self: &Arc<Self>, uri: QuackUri) -> Result<(), String> {
        let state = Arc::clone(&self.state);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let addr = format!("{}:{}", uri.host, uri.port);

        let server_thread = thread::spawn(move || {
            let rt = Runtime::new().expect("Failed to create tokio runtime");
            rt.block_on(run_axum_server(state, addr, shutdown_rx));
        });

        *self.shutdown_tx.lock().unwrap() = Some(shutdown_tx);
        *self.server_thread.lock().unwrap() = Some(server_thread);
        Ok(())
    }

    pub fn stop_accepting(&self) {
        if let Some(tx) = self.shutdown_tx.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }

    pub fn close(self: &Arc<Self>) {
        self.stop_accepting();
        if let Some(handle) = self.server_thread.lock().unwrap().take() {
            let _ = handle.join();
        }
    }
}

impl Drop for HttpQuackServer {
    fn drop(&mut self) {
        self.stop_accepting();
    }
}

// axum 服务器主循环（顶层 async fn，避免 nested async fn Handler 问题）
async fn run_axum_server(
    state: Arc<QuackServerState>,
    addr: String,
    shutdown_rx: oneshot::Receiver<()>,
) {
    use axum::{
        body::Bytes,
        extract::State,
        http::{header, HeaderMap, StatusCode},
        response::IntoResponse,
        routing::{get, options, post},
        Router,
    };

    async fn root_handler() -> &'static str {
        "This is a DuckDB Quack RPC endpoint. Use ATTACH 'quack:...' to connect here.\n"
    }

    async fn options_handler() -> impl IntoResponse {
        let mut headers = HeaderMap::new();
        headers.insert("Access-Control-Allow-Origin", "*".parse().unwrap());
        headers.insert(
            "Access-Control-Allow-Methods",
            "GET, POST, OPTIONS".parse().unwrap(),
        );
        headers.insert("Access-Control-Allow-Headers", "*".parse().unwrap());
        (StatusCode::NO_CONTENT, headers)
    }

    async fn quack_handler(
        State(state): State<Arc<QuackServerState>>,
        body: Bytes,
    ) -> impl IntoResponse {
        let response_bytes = handle_message(&state, &body);
        let mut headers = HeaderMap::new();
        headers.insert("Access-Control-Allow-Origin", "*".parse().unwrap());
        headers.insert(
            header::CONTENT_TYPE,
            "application/vnd.duckdb".parse().unwrap(),
        );
        (StatusCode::OK, headers, response_bytes)
    }

    let app = Router::new()
        .route("/", get(root_handler))
        .route("/quack", options(options_handler))
        .route("/quack", post(quack_handler))
        .with_state(state);

    let listener = match tokio::net::TcpListener::bind(&addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Failed to bind to {}: {}", addr, e);
            return;
        }
    };

    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
        })
        .await
        .ok();
}
