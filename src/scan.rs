/// quack_query / quack_query_by_name 扫描函数
/// 对应 C++ quack_scan.cpp
///
/// 用法:
///   SELECT * FROM quack_query('quack:localhost', 'SELECT 1+1');
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use duckdb::{
    core::{DataChunkHandle, Inserter, LogicalTypeHandle, LogicalTypeId as DuckDbTypeId},
    vtab::{BindInfo, InitInfo, TableFunctionInfo, VTab},
    Result,
};

use crate::{
    client::{connect_to_server, QuackClientConnection},
    message::{self, DataChunk, LogicalTypeId, QuackMessage, Value},
    uri::QuackUri,
};

// ── 辅助：把我们的 LogicalTypeId 转成 duckdb-rs 的 LogicalTypeId ─

fn to_duckdb_type(t: &LogicalTypeId) -> DuckDbTypeId {
    match t {
        LogicalTypeId::Boolean => DuckDbTypeId::Boolean,
        LogicalTypeId::Tinyint => DuckDbTypeId::Tinyint,
        LogicalTypeId::Smallint => DuckDbTypeId::Smallint,
        LogicalTypeId::Integer => DuckDbTypeId::Integer,
        LogicalTypeId::Bigint => DuckDbTypeId::Bigint,
        LogicalTypeId::Utinyint => DuckDbTypeId::UTinyint,
        LogicalTypeId::Usmallint => DuckDbTypeId::USmallint,
        LogicalTypeId::Uinteger => DuckDbTypeId::UInteger,
        LogicalTypeId::Ubigint => DuckDbTypeId::UBigint,
        LogicalTypeId::Float => DuckDbTypeId::Float,
        LogicalTypeId::Double => DuckDbTypeId::Double,
        LogicalTypeId::Timestamp
        | LogicalTypeId::TimestampS
        | LogicalTypeId::TimestampMs
        | LogicalTypeId::TimestampNs => DuckDbTypeId::Timestamp,
        LogicalTypeId::Date => DuckDbTypeId::Date,
        LogicalTypeId::Time => DuckDbTypeId::Time,
        LogicalTypeId::Hugeint => DuckDbTypeId::Hugeint,
        LogicalTypeId::Blob => DuckDbTypeId::Blob,
        _ => DuckDbTypeId::Varchar,
    }
}

// ── BindData ──────────────────────────────────────────────────

#[repr(C)]
pub struct QuackScanBindData {
    /// 服务器连接
    pub client_conn: Arc<QuackClientConnection>,
    /// 列类型（从 PrepareResponse 中获取）
    pub col_types: Vec<LogicalTypeId>,
    /// 列名
    pub col_names: Vec<String>,
    /// 初始结果批次（第一个 PREPARE 返回的 chunks）
    pub initial_chunks: Mutex<VecDeque<DataChunk>>,
    /// 是否还有更多数据要 FETCH
    pub needs_more_fetch: bool,
    /// 结果 UUID，用于 FETCH 请求
    pub result_uuid: (i64, u64),
}

// ── InitData ──────────────────────────────────────────────────

#[repr(C)]
pub struct QuackScanInitData {
    /// 本地缓冲队列
    pub pending: Mutex<VecDeque<DataChunk>>,
    /// 是否已完成
    pub done: std::sync::atomic::AtomicBool,
    /// 当前 batch 是否已从 initial_chunks 拿到
    pub initial_taken: std::sync::atomic::AtomicBool,
}

// ── VTab 实现 ─────────────────────────────────────────────────

pub struct QuackQueryVTab;

impl VTab for QuackQueryVTab {
    type InitData = QuackScanInitData;
    type BindData = QuackScanBindData;

    fn bind(bind: &BindInfo) -> Result<Self::BindData, Box<dyn std::error::Error>> {
        // 参数: uri (VARCHAR), sql (VARCHAR)
        let uri_str = bind.get_parameter(0).to_string();
        let sql = bind.get_parameter(1).to_string();

        // 可选参数 token
        // （duckdb-rs VTab 接口暂不支持 named_parameters，从 uri_str 中解析）

        // 解析 URI
        let initial_uri = QuackUri::new(&uri_str)
            .map_err(|e| format!("Invalid URI: {}", e))?;
        let enable_ssl = !initial_uri.is_local();
        let uri = QuackUri::with_ssl(&uri_str, enable_ssl)
            .map_err(|e| format!("Invalid URI: {}", e))?;

        // 从 URI 查询字符串中获取 token
        let token = initial_uri.token.clone().unwrap_or_default();
        if token.is_empty() {
            return Err("No authentication token found. Append ?token=xxx to the URI or create a secret: CREATE SECRET (TYPE quack, TOKEN 'xxx')".into());
        }

        // 连接服务器
        let client_conn = connect_to_server(&uri, &token)
            .map_err(|e| format!("Failed to connect to server: {}", e))?;

        // 发送 PREPARE 请求
        let req = message::make_prepare_request(&client_conn.connection_id, &sql);
        let resp = client_conn.request(&req)
            .map_err(|e| format!("PREPARE failed: {}", e))?;

        let prepare = match resp {
            QuackMessage::PrepareResponse(p) => p,
            _ => return Err("Unexpected response to PREPARE_REQUEST".into()),
        };

        // 注册输出列
        for (name, type_id) in prepare.result_names.iter().zip(prepare.result_types.iter()) {
            bind.add_result_column(name, LogicalTypeHandle::from(to_duckdb_type(type_id)));
        }

        let initial: VecDeque<DataChunk> = prepare.chunks.into_iter().collect();

        Ok(QuackScanBindData {
            client_conn,
            col_types: prepare.result_types,
            col_names: prepare.result_names,
            initial_chunks: Mutex::new(initial),
            needs_more_fetch: prepare.needs_more_fetch,
            result_uuid: prepare.result_uuid,
        })
    }

    fn init(_init: &InitInfo) -> Result<Self::InitData, Box<dyn std::error::Error>> {
        Ok(QuackScanInitData {
            pending: Mutex::new(VecDeque::new()),
            done: std::sync::atomic::AtomicBool::new(false),
            initial_taken: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn func(
        func: &TableFunctionInfo<Self>,
        output: &mut DataChunkHandle,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let bind_data = func.get_bind_data();
        let init_data = func.get_init_data();

        use std::sync::atomic::Ordering;

        if init_data.done.load(Ordering::Relaxed) {
            output.set_len(0);
            return Ok(());
        }

        // 1. 先从初始 chunks 里取（如果还没取过）
        if !init_data.initial_taken.load(Ordering::Relaxed) {
            let mut initial = bind_data.initial_chunks.lock().unwrap();
            if !initial.is_empty() {
                let chunk = initial.pop_front().unwrap();
                if initial.is_empty() {
                    init_data.initial_taken.store(true, Ordering::Relaxed);
                }
                drop(initial);
                write_chunk_to_output(output, &chunk, &bind_data.col_types)?;
                return Ok(());
            } else {
                init_data.initial_taken.store(true, Ordering::Relaxed);
            }
        }

        // 2. 从 pending 取
        {
            let mut pending = init_data.pending.lock().unwrap();
            if let Some(chunk) = pending.pop_front() {
                drop(pending);
                write_chunk_to_output(output, &chunk, &bind_data.col_types)?;
                return Ok(());
            }
        }

        // 3. 如果还有更多，发送 FETCH 请求
        if bind_data.needs_more_fetch {
            let req = message::make_fetch_request(
                &bind_data.client_conn.connection_id,
                bind_data.result_uuid,
            );
            let resp = bind_data
                .client_conn
                .request_with_types(&req, &bind_data.col_types)
                .map_err(|e| format!("FETCH failed: {}", e))?;

            match resp {
                QuackMessage::FetchResponse(fr) => {
                    if fr.chunks.is_empty() {
                        // 服务端说没有更多了
                        init_data.done.store(true, Ordering::Relaxed);
                        output.set_len(0);
                    } else {
                        let mut pending = init_data.pending.lock().unwrap();
                        for c in fr.chunks {
                            pending.push_back(c);
                        }
                        drop(pending);
                        // 递归取第一个
                        let mut pending = init_data.pending.lock().unwrap();
                        if let Some(chunk) = pending.pop_front() {
                            drop(pending);
                            write_chunk_to_output(output, &chunk, &bind_data.col_types)?;
                        } else {
                            output.set_len(0);
                        }
                    }
                }
                _ => {
                    return Err("Unexpected response to FETCH_REQUEST".into());
                }
            }
        } else {
            // 没有更多数据
            init_data.done.store(true, Ordering::Relaxed);
            output.set_len(0);
        }

        Ok(())
    }

    fn parameters() -> Option<Vec<LogicalTypeHandle>> {
        Some(vec![
            LogicalTypeHandle::from(DuckDbTypeId::Varchar), // uri
            LogicalTypeHandle::from(DuckDbTypeId::Varchar), // sql
        ])
    }
}

// ── 写一个 DataChunk 到 DuckDB 输出 ──────────────────────────

fn write_chunk_to_output(
    output: &mut DataChunkHandle,
    chunk: &DataChunk,
    col_types: &[LogicalTypeId],
) -> Result<(), Box<dyn std::error::Error>> {
    let row_count = chunk.row_count;
    if row_count == 0 {
        output.set_len(0);
        return Ok(());
    }

    for (col_idx, type_id) in col_types.iter().enumerate() {
        if col_idx >= chunk.columns.len() {
            break;
        }
        let col = &chunk.columns[col_idx];
        let mut flat = output.flat_vector(col_idx);

        for row in 0..row_count {
            let val = col.get(row).unwrap_or(&Value::Null);
            write_value_to_flat(&mut flat, row, val, type_id)?;
        }
    }

    output.set_len(row_count);
    Ok(())
}

fn write_value_to_flat(
    flat: &mut duckdb::core::FlatVector,
    row: usize,
    val: &Value,
    _type_id: &LogicalTypeId,
) -> Result<(), Box<dyn std::error::Error>> {
    match val {
        Value::Null => {
            flat.set_null(row);
        }
        Value::Boolean(b) => unsafe { flat.as_mut_slice::<bool>()[row] = *b },
        Value::Int8(n) => unsafe { flat.as_mut_slice::<i8>()[row] = *n },
        Value::Int16(n) => unsafe { flat.as_mut_slice::<i16>()[row] = *n },
        Value::Int32(n) => unsafe { flat.as_mut_slice::<i32>()[row] = *n },
        Value::Int64(n) => unsafe { flat.as_mut_slice::<i64>()[row] = *n },
        Value::UInt8(n) => unsafe { flat.as_mut_slice::<u8>()[row] = *n },
        Value::UInt16(n) => unsafe { flat.as_mut_slice::<u16>()[row] = *n },
        Value::UInt32(n) => unsafe { flat.as_mut_slice::<u32>()[row] = *n },
        Value::UInt64(n) => unsafe { flat.as_mut_slice::<u64>()[row] = *n },
        Value::Float32(f) => unsafe { flat.as_mut_slice::<f32>()[row] = *f },
        Value::Float64(f) => unsafe { flat.as_mut_slice::<f64>()[row] = *f },
        Value::Varchar(s) => {
            flat.insert(row, s.as_str());
        }
        Value::Blob(b) => {
            flat.insert(row, b.as_slice());
        }
        Value::Hugeint(hi, lo) => {
            let v = ((*hi as i128) << 64) | (*lo as i128);
            unsafe { flat.as_mut_slice::<i128>()[row] = v };
        }
    }
    Ok(())
}

// ── Token 提取辅助 ────────────────────────────────────────────

/// 从 URI 中提取 token（暂不支持，返回 None，需通过 DuckDB Secret 提供）
/// 实际项目中应通过 libduckdb-sys C API 查询 secret manager
fn extract_token_from_uri(uri: &str) -> Option<String> {
    // 格式: quack:host:port?token=xxx （扩展格式，非标准）
    uri.find("?token=").map(|pos| uri[pos + 7..].to_string())
}

pub const EXTENSION_NAME: &str = "quack";
