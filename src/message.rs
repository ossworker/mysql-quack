/// 消息协议层 — 对应 C++ quack_message.hpp / serialize_quack_message.cpp
///
/// 二进制格式（与 C++ 端兼容）：
///   [Header 块] [Body 块]
///   每块: [4字节 payload 长度][payload]
///
/// Header 字段:
///   1: type (u8)
///   2: connection_id (string)
///   3: client_query_id (optional u64)
///
/// 每个字段格式: [field_id: u32][value bytes]
/// String: [len: u32][utf8 bytes]
/// Optional<u64>: [has_value: u8][u64 if has_value]
use std::io::{self, Cursor, Read};

// ── 类型定义 ──────────────────────────────────────────────────

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageType {
    Invalid = 0,
    ConnectionRequest = 1,
    ConnectionResponse = 2,
    PrepareRequest = 3,
    PrepareResponse = 4,
    FetchRequest = 7,
    FetchResponse = 8,
    AppendRequest = 9,
    SuccessResponse = 10,
    DisconnectMessage = 11,
    ErrorResponse = 100,
}

impl MessageType {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Invalid),
            1 => Some(Self::ConnectionRequest),
            2 => Some(Self::ConnectionResponse),
            3 => Some(Self::PrepareRequest),
            4 => Some(Self::PrepareResponse),
            7 => Some(Self::FetchRequest),
            8 => Some(Self::FetchResponse),
            9 => Some(Self::AppendRequest),
            10 => Some(Self::SuccessResponse),
            11 => Some(Self::DisconnectMessage),
            100 => Some(Self::ErrorResponse),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Invalid => "INVALID",
            Self::ConnectionRequest => "CONNECTION_REQUEST",
            Self::ConnectionResponse => "CONNECTION_RESPONSE",
            Self::PrepareRequest => "PREPARE_REQUEST",
            Self::PrepareResponse => "PREPARE_RESPONSE",
            Self::FetchRequest => "FETCH_REQUEST",
            Self::FetchResponse => "FETCH_RESPONSE",
            Self::AppendRequest => "APPEND_REQUEST",
            Self::SuccessResponse => "SUCCESS_RESPONSE",
            Self::DisconnectMessage => "DISCONNECT_MESSAGE",
            Self::ErrorResponse => "ERROR_RESPONSE",
        }
    }
}

// ── DuckDB LogicalType 的简化表示 ─────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum LogicalTypeId {
    Invalid = 0,
    Boolean = 1,
    Tinyint = 2,
    Smallint = 3,
    Integer = 4,
    Bigint = 5,
    Utinyint = 6,
    Usmallint = 7,
    Uinteger = 8,
    Ubigint = 9,
    Float = 10,
    Double = 11,
    Timestamp = 12,
    Date = 13,
    Time = 14,
    Interval = 15,
    Hugeint = 16,
    Varchar = 17,
    Blob = 18,
    Decimal = 19,
    TimestampS = 20,
    TimestampMs = 21,
    TimestampNs = 22,
    Enum = 23,
    List = 24,
    Struct = 25,
    Map = 26,
    Json = 101,
    Uuid = 102,
}

impl LogicalTypeId {
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Boolean,
            2 => Self::Tinyint,
            3 => Self::Smallint,
            4 => Self::Integer,
            5 => Self::Bigint,
            6 => Self::Utinyint,
            7 => Self::Usmallint,
            8 => Self::Uinteger,
            9 => Self::Ubigint,
            10 => Self::Float,
            11 => Self::Double,
            12 => Self::Timestamp,
            13 => Self::Date,
            14 => Self::Time,
            15 => Self::Interval,
            16 => Self::Hugeint,
            17 => Self::Varchar,
            18 => Self::Blob,
            _ => Self::Varchar, // fallback
        }
    }
}

// ── 数据行值 ──────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub enum Value {
    Null,
    Boolean(bool),
    Int8(i8),
    Int16(i16),
    Int32(i32),
    Int64(i64),
    UInt8(u8),
    UInt16(u16),
    UInt32(u32),
    UInt64(u64),
    Float32(f32),
    Float64(f64),
    Varchar(String),
    Blob(Vec<u8>),
    /// hugeint: high 64 bits + low 64 bits
    Hugeint(i64, u64),
}

// ── 列定义 ────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Column {
    pub name: String,
    pub type_id: LogicalTypeId,
}

// ── DataChunk：一批行数据 ──────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct DataChunk {
    pub columns: Vec<Vec<Value>>, // columns[col_idx][row_idx]
    pub row_count: usize,
}

impl DataChunk {
    pub fn new(col_count: usize) -> Self {
        Self {
            columns: vec![Vec::new(); col_count],
            row_count: 0,
        }
    }
}

// ── 消息头 ────────────────────────────────────────────────────

#[derive(Clone, Debug, Default)]
pub struct MessageHeader {
    pub msg_type: u8, // raw MessageType byte
    pub connection_id: String,
    pub client_query_id: Option<u64>,
}

// ── 各消息结构体 ──────────────────────────────────────────────

#[derive(Debug)]
pub struct ConnectionRequestMessage {
    pub connection_id: String,
    pub auth_string: String,
    pub client_duckdb_version: String,
    pub client_platform: String,
    pub min_supported_quack_version: u64,
    pub max_supported_quack_version: u64,
}

#[derive(Debug)]
pub struct ConnectionResponseMessage {
    pub connection_id: String,
    pub server_duckdb_version: String,
    pub server_platform: String,
    pub quack_version: u64,
}

#[derive(Debug)]
pub struct PrepareRequestMessage {
    pub connection_id: String,
    pub client_query_id: Option<u64>,
    pub sql_query: String,
}

#[derive(Debug)]
pub struct PrepareResponseMessage {
    pub result_types: Vec<LogicalTypeId>,
    pub result_names: Vec<String>,
    pub needs_more_fetch: bool,
    pub chunks: Vec<DataChunk>,
    /// hugeint (high, low)
    pub result_uuid: (i64, u64),
}

#[derive(Debug)]
pub struct FetchRequestMessage {
    pub connection_id: String,
    pub client_query_id: Option<u64>,
    /// hugeint (high, low)
    pub uuid: (i64, u64),
}

#[derive(Debug)]
pub struct FetchResponseMessage {
    pub chunks: Vec<DataChunk>,
    pub batch_index: Option<u64>,
}

#[derive(Debug)]
pub struct AppendRequestMessage {
    pub connection_id: String,
    pub schema_name: String,
    pub table_name: String,
    pub chunk: DataChunk,
    pub col_types: Vec<LogicalTypeId>,
}

#[derive(Debug)]
pub struct DisconnectMessage {
    pub connection_id: String,
}

#[derive(Debug, Default)]
pub struct SuccessResponse;

#[derive(Debug)]
pub struct ErrorResponseMessage {
    pub message: String,
}

// ── 枚举包装 ──────────────────────────────────────────────────

#[derive(Debug)]
pub enum QuackMessage {
    ConnectionRequest(ConnectionRequestMessage),
    ConnectionResponse(ConnectionResponseMessage),
    PrepareRequest(PrepareRequestMessage),
    PrepareResponse(PrepareResponseMessage),
    FetchRequest(FetchRequestMessage),
    FetchResponse(FetchResponseMessage),
    AppendRequest(AppendRequestMessage),
    Disconnect(DisconnectMessage),
    Success(SuccessResponse),
    Error(ErrorResponseMessage),
}

impl QuackMessage {
    pub fn msg_type(&self) -> MessageType {
        match self {
            Self::ConnectionRequest(_) => MessageType::ConnectionRequest,
            Self::ConnectionResponse(_) => MessageType::ConnectionResponse,
            Self::PrepareRequest(_) => MessageType::PrepareRequest,
            Self::PrepareResponse(_) => MessageType::PrepareResponse,
            Self::FetchRequest(_) => MessageType::FetchRequest,
            Self::FetchResponse(_) => MessageType::FetchResponse,
            Self::AppendRequest(_) => MessageType::AppendRequest,
            Self::Disconnect(_) => MessageType::DisconnectMessage,
            Self::Success(_) => MessageType::SuccessResponse,
            Self::Error(_) => MessageType::ErrorResponse,
        }
    }

    pub fn connection_id(&self) -> &str {
        match self {
            Self::ConnectionRequest(m) => &m.connection_id,
            Self::ConnectionResponse(m) => &m.connection_id,
            Self::PrepareRequest(m) => &m.connection_id,
            Self::FetchRequest(m) => &m.connection_id,
            Self::AppendRequest(m) => &m.connection_id,
            Self::Disconnect(m) => &m.connection_id,
            _ => "",
        }
    }
}

// ══════════════════════════════════════════════════════════════
// 二进制编码/解码
// 格式与 DuckDB BinarySerializer 兼容：
//   每个"Begin/End"块 = 4字节 payload 长度 + payload
//   payload 内每个字段: [field_id: u32 LE][data...]
//   string: [len: u32 LE][utf8]
//   optional_idx: [u64 LE, 0xFFFFFFFF_FFFFFFFF 表示 None]
//   bool: u8
//   u8/i8: 1 byte
//   u16/i16: 2 bytes LE
//   u32/i32: 4 bytes LE
//   u64/i64: 8 bytes LE
//   hugeint: [upper: i64 LE][lower: u64 LE]
// ══════════════════════════════════════════════════════════════

const INVALID_IDX: u64 = u64::MAX;

// ── 底层写辅助 ────────────────────────────────────────────────

#[inline]
fn write_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}
#[inline]
fn write_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
#[inline]
fn write_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
#[inline]
fn write_i64(out: &mut Vec<u8>, v: i64) {
    out.extend_from_slice(&v.to_le_bytes());
}
#[inline]
fn write_string(out: &mut Vec<u8>, s: &str) {
    write_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}
#[inline]
fn write_optional_u64(out: &mut Vec<u8>, v: Option<u64>) {
    match v {
        Some(n) => write_u64(out, n),
        None => write_u64(out, INVALID_IDX),
    }
}
#[inline]
fn write_bool(out: &mut Vec<u8>, v: bool) {
    write_u8(out, if v { 1 } else { 0 });
}
#[inline]
fn write_field_id(out: &mut Vec<u8>, id: u32) {
    write_u32(out, id);
}

// 将 payload 作为 block 写入 out: [len: u32 LE][payload]
#[inline]
fn write_block_into(out: &mut Vec<u8>, payload: &[u8]) {
    write_u32(out, payload.len() as u32);
    out.extend_from_slice(payload);
}

// ── 底层读辅助 ────────────────────────────────────────────────

fn read_u8(cur: &mut Cursor<&[u8]>) -> io::Result<u8> {
    let mut buf = [0u8; 1];
    cur.read_exact(&mut buf)?;
    Ok(buf[0])
}
fn read_u32(cur: &mut Cursor<&[u8]>) -> io::Result<u32> {
    let mut buf = [0u8; 4];
    cur.read_exact(&mut buf)?;
    Ok(u32::from_le_bytes(buf))
}
fn read_u64(cur: &mut Cursor<&[u8]>) -> io::Result<u64> {
    let mut buf = [0u8; 8];
    cur.read_exact(&mut buf)?;
    Ok(u64::from_le_bytes(buf))
}
fn read_i64(cur: &mut Cursor<&[u8]>) -> io::Result<i64> {
    let mut buf = [0u8; 8];
    cur.read_exact(&mut buf)?;
    Ok(i64::from_le_bytes(buf))
}
fn read_string(cur: &mut Cursor<&[u8]>) -> io::Result<String> {
    let len = read_u32(cur)? as usize;
    let mut buf = vec![0u8; len];
    cur.read_exact(&mut buf)?;
    String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}
fn read_optional_u64(cur: &mut Cursor<&[u8]>) -> io::Result<Option<u64>> {
    let v = read_u64(cur)?;
    Ok(if v == INVALID_IDX { None } else { Some(v) })
}
fn read_bool(cur: &mut Cursor<&[u8]>) -> io::Result<bool> {
    Ok(read_u8(cur)? != 0)
}

/// 读取一个块 -> 返回 payload 的 Cursor
fn read_block<'a>(cur: &mut Cursor<&'a [u8]>) -> io::Result<Cursor<&'a [u8]>> {
    let len = read_u32(cur)? as usize;
    let pos = cur.position() as usize;
    let data = cur.get_ref();
    if pos + len > data.len() {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "block too short"));
    }
    let slice = &data[pos..pos + len];
    cur.set_position((pos + len) as u64);
    Ok(Cursor::new(slice))
}

/// 读取字段 ID
fn read_field_id(cur: &mut Cursor<&[u8]>) -> io::Result<u32> {
    read_u32(cur)
}

// ── DataChunk 序列化 ──────────────────────────────────────────

fn serialize_value(out: &mut Vec<u8>, v: &Value) {
    match v {
        Value::Null => write_u8(out, 0), // is_null flag
        Value::Boolean(b) => {
            write_u8(out, 1);
            write_bool(out, *b);
        }
        Value::Int8(n) => {
            write_u8(out, 1);
            out.push(*n as u8);
        }
        Value::Int16(n) => {
            write_u8(out, 1);
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::Int32(n) => {
            write_u8(out, 1);
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::Int64(n) => {
            write_u8(out, 1);
            write_i64(out, *n);
        }
        Value::UInt8(n) => {
            write_u8(out, 1);
            out.push(*n);
        }
        Value::UInt16(n) => {
            write_u8(out, 1);
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::UInt32(n) => {
            write_u8(out, 1);
            out.extend_from_slice(&n.to_le_bytes());
        }
        Value::UInt64(n) => {
            write_u8(out, 1);
            write_u64(out, *n);
        }
        Value::Float32(f) => {
            write_u8(out, 1);
            out.extend_from_slice(&f.to_le_bytes());
        }
        Value::Float64(f) => {
            write_u8(out, 1);
            out.extend_from_slice(&f.to_le_bytes());
        }
        Value::Varchar(s) => {
            write_u8(out, 1);
            write_string(out, s);
        }
        Value::Blob(b) => {
            write_u8(out, 1);
            write_u32(out, b.len() as u32);
            out.extend_from_slice(b);
        }
        Value::Hugeint(hi, lo) => {
            write_u8(out, 1);
            write_i64(out, *hi);
            write_u64(out, *lo);
        }
    }
}

fn serialize_chunk_into(out: &mut Vec<u8>, chunk: &DataChunk, col_types: &[LogicalTypeId]) {
    // row_count
    write_u32(out, chunk.row_count as u32);
    // col_count
    write_u32(out, col_types.len() as u32);
    for (col_idx, _col_type) in col_types.iter().enumerate() {
        let col = &chunk.columns[col_idx];
        for row in 0..chunk.row_count {
            let val = col.get(row).unwrap_or(&Value::Null);
            serialize_value(out, val);
        }
    }
}

fn serialize_chunk(chunk: &DataChunk, col_types: &[LogicalTypeId]) -> Vec<u8> {
    let mut out = Vec::new();
    serialize_chunk_into(&mut out, chunk, col_types);
    out
}

fn deserialize_value(cur: &mut Cursor<&[u8]>, type_id: &LogicalTypeId) -> io::Result<Value> {
    let is_valid = read_u8(cur)?;
    if is_valid == 0 {
        return Ok(Value::Null);
    }
    Ok(match type_id {
        LogicalTypeId::Boolean => Value::Boolean(read_bool(cur)?),
        LogicalTypeId::Tinyint => Value::Int8(read_u8(cur)? as i8),
        LogicalTypeId::Smallint => {
            let mut b = [0u8; 2];
            cur.read_exact(&mut b)?;
            Value::Int16(i16::from_le_bytes(b))
        }
        LogicalTypeId::Integer => {
            let mut b = [0u8; 4];
            cur.read_exact(&mut b)?;
            Value::Int32(i32::from_le_bytes(b))
        }
        LogicalTypeId::Bigint | LogicalTypeId::Timestamp | LogicalTypeId::TimestampS
        | LogicalTypeId::TimestampMs | LogicalTypeId::TimestampNs | LogicalTypeId::Date
        | LogicalTypeId::Time => Value::Int64(read_i64(cur)?),
        LogicalTypeId::Utinyint => Value::UInt8(read_u8(cur)?),
        LogicalTypeId::Usmallint => {
            let mut b = [0u8; 2];
            cur.read_exact(&mut b)?;
            Value::UInt16(u16::from_le_bytes(b))
        }
        LogicalTypeId::Uinteger => {
            let mut b = [0u8; 4];
            cur.read_exact(&mut b)?;
            Value::UInt32(u32::from_le_bytes(b))
        }
        LogicalTypeId::Ubigint => Value::UInt64(read_u64(cur)?),
        LogicalTypeId::Float => {
            let mut b = [0u8; 4];
            cur.read_exact(&mut b)?;
            Value::Float32(f32::from_le_bytes(b))
        }
        LogicalTypeId::Double | LogicalTypeId::Decimal => {
            let mut b = [0u8; 8];
            cur.read_exact(&mut b)?;
            Value::Float64(f64::from_le_bytes(b))
        }
        LogicalTypeId::Varchar | LogicalTypeId::Json | LogicalTypeId::Enum => {
            Value::Varchar(read_string(cur)?)
        }
        LogicalTypeId::Blob => {
            let len = read_u32(cur)? as usize;
            let mut buf = vec![0u8; len];
            cur.read_exact(&mut buf)?;
            Value::Blob(buf)
        }
        LogicalTypeId::Hugeint | LogicalTypeId::Uuid => {
            let hi = read_i64(cur)?;
            let lo = read_u64(cur)?;
            Value::Hugeint(hi, lo)
        }
        _ => {
            // fallback: 读为 varchar
            Value::Varchar(read_string(cur)?)
        }
    })
}

fn deserialize_chunk(
    cur: &mut Cursor<&[u8]>,
    col_types: &[LogicalTypeId],
) -> io::Result<DataChunk> {
    let row_count = read_u32(cur)? as usize;
    let col_count = read_u32(cur)? as usize;
    let mut chunk = DataChunk {
        columns: vec![Vec::with_capacity(row_count); col_count],
        row_count,
    };
    for col_idx in 0..col_count {
        let type_id = col_types.get(col_idx).unwrap_or(&LogicalTypeId::Varchar);
        for _ in 0..row_count {
            let v = deserialize_value(cur, type_id)?;
            chunk.columns[col_idx].push(v);
        }
    }
    Ok(chunk)
}

// ── serialize_logical_types ───────────────────────────────────

fn serialize_logical_type(out: &mut Vec<u8>, t: &LogicalTypeId) {
    // DuckDB LogicalTypeId 值作为 u8
    write_u8(out, t.clone() as u8);
}

fn deserialize_logical_type(cur: &mut Cursor<&[u8]>) -> io::Result<LogicalTypeId> {
    let v = read_u8(cur)?;
    Ok(LogicalTypeId::from_u8(v))
}

fn serialize_type_list(out: &mut Vec<u8>, types: &[LogicalTypeId]) {
    write_u32(out, types.len() as u32);
    for t in types {
        serialize_logical_type(out, t);
    }
}

fn deserialize_type_list(cur: &mut Cursor<&[u8]>) -> io::Result<Vec<LogicalTypeId>> {
    let count = read_u32(cur)? as usize;
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        result.push(deserialize_logical_type(cur)?);
    }
    Ok(result)
}

fn serialize_string_list(out: &mut Vec<u8>, names: &[String]) {
    write_u32(out, names.len() as u32);
    for n in names {
        write_string(out, n);
    }
}

fn deserialize_string_list(cur: &mut Cursor<&[u8]>) -> io::Result<Vec<String>> {
    let count = read_u32(cur)? as usize;
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        result.push(read_string(cur)?);
    }
    Ok(result)
}

fn serialize_chunk_list(out: &mut Vec<u8>, chunks: &[DataChunk], col_types: &[LogicalTypeId]) {
    write_u32(out, chunks.len() as u32);
    for chunk in chunks {
        // 先序列化到临时 buffer 获取长度
        let mut data = Vec::new();
        serialize_chunk_into(&mut data, chunk, col_types);
        write_u32(out, data.len() as u32);
        out.extend_from_slice(&data);
    }
}

fn deserialize_chunk_list(
    cur: &mut Cursor<&[u8]>,
    col_types: &[LogicalTypeId],
) -> io::Result<Vec<DataChunk>> {
    let count = read_u32(cur)? as usize;
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        let len = read_u32(cur)? as usize;
        let pos = cur.position() as usize;
        let data = cur.get_ref();
        if pos + len > data.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "chunk list eof"));
        }
        let chunk_slice = &data[pos..pos + len];
        cur.set_position((pos + len) as u64);
        let mut chunk_cur = Cursor::new(chunk_slice);
        result.push(deserialize_chunk(&mut chunk_cur, col_types)?);
    }
    Ok(result)
}

// ══════════════════════════════════════════════════════════════
// QuackMessage 的 to_bytes / from_bytes
// ══════════════════════════════════════════════════════════════

/// 将消息序列化为字节流（包含 header + body 两个块）
pub fn encode_message(msg: &QuackMessage) -> Vec<u8> {
    let header_payload = encode_header(msg);
    let body_payload = encode_body(msg);
    let mut out = Vec::with_capacity(8 + header_payload.len() + body_payload.len());
    write_block_into(&mut out, &header_payload);
    write_block_into(&mut out, &body_payload);
    out
}

fn encode_header(msg: &QuackMessage) -> Vec<u8> {
    let mut p = Vec::new();
    // field 1: type (u8)
    write_field_id(&mut p, 1);
    write_u8(&mut p, msg.msg_type() as u8);
    // field 2: connection_id (string)
    write_field_id(&mut p, 2);
    write_string(&mut p, msg.connection_id());
    // field 3: client_query_id (optional u64)
    write_field_id(&mut p, 3);
    let qid = match msg {
        QuackMessage::PrepareRequest(m) => m.client_query_id,
        QuackMessage::FetchRequest(m) => m.client_query_id,
        _ => None,
    };
    write_optional_u64(&mut p, qid);
    p
}

fn encode_body(msg: &QuackMessage) -> Vec<u8> {
    let mut p = Vec::new();
    match msg {
        QuackMessage::ConnectionRequest(m) => {
            write_field_id(&mut p, 1);
            write_string(&mut p, &m.auth_string);
            write_field_id(&mut p, 2);
            write_string(&mut p, &m.client_duckdb_version);
            write_field_id(&mut p, 3);
            write_string(&mut p, &m.client_platform);
            write_field_id(&mut p, 4);
            write_u64(&mut p, m.min_supported_quack_version);
            write_field_id(&mut p, 5);
            write_u64(&mut p, m.max_supported_quack_version);
        }
        QuackMessage::ConnectionResponse(m) => {
            write_field_id(&mut p, 1);
            write_string(&mut p, &m.server_duckdb_version);
            write_field_id(&mut p, 2);
            write_string(&mut p, &m.server_platform);
            write_field_id(&mut p, 3);
            write_u64(&mut p, m.quack_version);
        }
        QuackMessage::PrepareRequest(m) => {
            write_field_id(&mut p, 1);
            write_string(&mut p, &m.sql_query);
        }
        QuackMessage::PrepareResponse(m) => {
            write_field_id(&mut p, 1);
            serialize_type_list(&mut p, &m.result_types);
            write_field_id(&mut p, 2);
            serialize_string_list(&mut p, &m.result_names);
            write_field_id(&mut p, 3);
            write_bool(&mut p, m.needs_more_fetch);
            write_field_id(&mut p, 4);
            serialize_chunk_list(&mut p, &m.chunks, &m.result_types);
            write_field_id(&mut p, 5);
            write_i64(&mut p, m.result_uuid.0);
            write_u64(&mut p, m.result_uuid.1);
        }
        QuackMessage::FetchRequest(m) => {
            write_field_id(&mut p, 1);
            write_i64(&mut p, m.uuid.0);
            write_u64(&mut p, m.uuid.1);
        }
        QuackMessage::FetchResponse(m) => {
            // chunk list — 类型在前面已经知道，这里先写 chunk count 即可
            // 但 FetchResponse 不携带类型信息，所以 col_types 需要从外部上下文提供
            // 在 server 端序列化时我们可以拿到类型，这里用 placeholder 写 0 chunks
            // 实际上 server 端会用 encode_fetch_response 函数
            write_field_id(&mut p, 1);
            write_u32(&mut p, m.chunks.len() as u32);
            // batch_index
            write_field_id(&mut p, 2);
            write_optional_u64(&mut p, m.batch_index);
        }
        QuackMessage::AppendRequest(m) => {
            write_field_id(&mut p, 1);
            write_string(&mut p, &m.schema_name);
            write_field_id(&mut p, 2);
            write_string(&mut p, &m.table_name);
            write_field_id(&mut p, 3);
            let chunk_data = serialize_chunk(&m.chunk, &m.col_types);
            write_u32(&mut p, chunk_data.len() as u32);
            p.extend_from_slice(&chunk_data);
        }
        QuackMessage::Disconnect(_) => {
            // no body
        }
        QuackMessage::Success(_) => {
            // no body
        }
        QuackMessage::Error(m) => {
            write_field_id(&mut p, 1);
            write_string(&mut p, &m.message);
        }
    }
    p
}

/// 专门为 FetchResponse 提供带类型信息的序列化
pub fn encode_fetch_response(chunks: &[DataChunk], col_types: &[LogicalTypeId], batch_index: Option<u64>) -> Vec<u8> {
    let connection_id = "";
    // header
    let mut header_p = Vec::new();
    write_field_id(&mut header_p, 1);
    write_u8(&mut header_p, MessageType::FetchResponse as u8);
    write_field_id(&mut header_p, 2);
    write_string(&mut header_p, connection_id);
    write_field_id(&mut header_p, 3);
    write_optional_u64(&mut header_p, None);
    // body
    let mut body_p = Vec::new();
    write_field_id(&mut body_p, 1);
    serialize_chunk_list(&mut body_p, chunks, col_types);
    write_field_id(&mut body_p, 2);
    write_optional_u64(&mut body_p, batch_index);
    // 拼合
    let mut out = Vec::new();
    write_block_into(&mut out, &header_p);
    write_block_into(&mut out, &body_p);
    out
}

/// 解码消息（需要已知 col_types 用于 FetchResponse/PrepareResponse 的 chunk 解码）
pub fn decode_message(data: &[u8]) -> io::Result<QuackMessage> {
    decode_message_with_types(data, &[])
}

pub fn decode_message_with_types(data: &[u8], col_types: &[LogicalTypeId]) -> io::Result<QuackMessage> {
    let mut cur = Cursor::new(data);

    // 读 header 块
    let mut header_cur = read_block(&mut cur)?;
    let header = decode_header(&mut header_cur)?;

    // 读 body 块
    let mut body_cur = read_block(&mut cur)?;
    let msg_type = MessageType::from_u8(header.msg_type)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unknown message type"))?;

    decode_body(&mut body_cur, msg_type, header, col_types)
}

fn decode_header(cur: &mut Cursor<&[u8]>) -> io::Result<MessageHeader> {
    let mut h = MessageHeader::default();
    // 读取所有字段直到 EOF
    loop {
        if cur.position() >= cur.get_ref().len() as u64 {
            break;
        }
        let field_id = match read_field_id(cur) {
            Ok(id) => id,
            Err(_) => break,
        };
        match field_id {
            1 => h.msg_type = read_u8(cur)?,
            2 => h.connection_id = read_string(cur)?,
            3 => h.client_query_id = read_optional_u64(cur)?,
            _ => {} // 跳过未知字段（前向兼容）
        }
    }
    Ok(h)
}

fn decode_body(
    cur: &mut Cursor<&[u8]>,
    msg_type: MessageType,
    header: MessageHeader,
    col_types: &[LogicalTypeId],
) -> io::Result<QuackMessage> {
    Ok(match msg_type {
        MessageType::ConnectionRequest => {
            let mut auth = String::new();
            let mut client_ver = String::new();
            let mut client_plat = String::new();
            let mut min_ver = 1u64;
            let mut max_ver = 1u64;
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                match fid {
                    1 => auth = read_string(cur)?,
                    2 => client_ver = read_string(cur)?,
                    3 => client_plat = read_string(cur)?,
                    4 => min_ver = read_u64(cur)?,
                    5 => max_ver = read_u64(cur)?,
                    _ => {}
                }
            }
            QuackMessage::ConnectionRequest(ConnectionRequestMessage {
                connection_id: header.connection_id,
                auth_string: auth,
                client_duckdb_version: client_ver,
                client_platform: client_plat,
                min_supported_quack_version: min_ver,
                max_supported_quack_version: max_ver,
            })
        }
        MessageType::ConnectionResponse => {
            let mut server_ver = String::new();
            let mut server_plat = String::new();
            let mut quack_ver = 1u64;
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                match fid {
                    1 => server_ver = read_string(cur)?,
                    2 => server_plat = read_string(cur)?,
                    3 => quack_ver = read_u64(cur)?,
                    _ => {}
                }
            }
            QuackMessage::ConnectionResponse(ConnectionResponseMessage {
                connection_id: header.connection_id,
                server_duckdb_version: server_ver,
                server_platform: server_plat,
                quack_version: quack_ver,
            })
        }
        MessageType::PrepareRequest => {
            let mut sql = String::new();
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                if fid == 1 { sql = read_string(cur)? }
            }
            QuackMessage::PrepareRequest(PrepareRequestMessage {
                connection_id: header.connection_id,
                client_query_id: header.client_query_id,
                sql_query: sql,
            })
        }
        MessageType::PrepareResponse => {
            let mut result_types = Vec::new();
            let mut result_names = Vec::new();
            let mut needs_more_fetch = false;
            let mut chunks = Vec::new();
            let mut uuid = (0i64, 0u64);
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                match fid {
                    1 => result_types = deserialize_type_list(cur)?,
                    2 => result_names = deserialize_string_list(cur)?,
                    3 => needs_more_fetch = read_bool(cur)?,
                    4 => chunks = deserialize_chunk_list(cur, &result_types)?,
                    5 => {
                        uuid.0 = read_i64(cur)?;
                        uuid.1 = read_u64(cur)?;
                    }
                    _ => {}
                }
            }
            QuackMessage::PrepareResponse(PrepareResponseMessage {
                result_types,
                result_names,
                needs_more_fetch,
                chunks,
                result_uuid: uuid,
            })
        }
        MessageType::FetchRequest => {
            let mut uuid = (0i64, 0u64);
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                if fid == 1 {
                    uuid.0 = read_i64(cur)?;
                    uuid.1 = read_u64(cur)?;
                }
            }
            QuackMessage::FetchRequest(FetchRequestMessage {
                connection_id: header.connection_id,
                client_query_id: header.client_query_id,
                uuid,
            })
        }
        MessageType::FetchResponse => {
            let mut chunks = Vec::new();
            let mut batch_index = None;
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                match fid {
                    1 => chunks = deserialize_chunk_list(cur, col_types)?,
                    2 => batch_index = read_optional_u64(cur)?,
                    _ => {}
                }
            }
            QuackMessage::FetchResponse(FetchResponseMessage { chunks, batch_index })
        }
        MessageType::AppendRequest => {
            let mut schema_name = String::new();
            let mut table_name = String::new();
            let mut chunk = DataChunk::default();
            // AppendRequest 不携带类型信息，使用传入的 col_types
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                match fid {
                    1 => schema_name = read_string(cur)?,
                    2 => table_name = read_string(cur)?,
                    3 => {
                        let len = read_u32(cur)? as usize;
                        let pos = cur.position() as usize;
                        let data = cur.get_ref();
                        if pos + len <= data.len() {
                            let mut c = Cursor::new(&data[pos..pos + len]);
                            chunk = deserialize_chunk(&mut c, col_types)?;
                            cur.set_position((pos + len) as u64);
                        }
                    }
                    _ => {}
                }
            }
            QuackMessage::AppendRequest(AppendRequestMessage {
                connection_id: header.connection_id,
                schema_name,
                table_name,
                chunk,
                col_types: col_types.to_vec(),
            })
        }
        MessageType::DisconnectMessage => {
            QuackMessage::Disconnect(DisconnectMessage {
                connection_id: header.connection_id,
            })
        }
        MessageType::SuccessResponse => QuackMessage::Success(SuccessResponse),
        MessageType::ErrorResponse => {
            let mut message = String::new();
            loop {
                if cur.position() >= cur.get_ref().len() as u64 {
                    break;
                }
                let fid = match read_field_id(cur) {
                    Ok(id) => id,
                    Err(_) => break,
                };
                if fid == 1 { message = read_string(cur)? }
            }
            QuackMessage::Error(ErrorResponseMessage { message })
        }
        _ => {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported message type"))
        }
    })
}

// ── 便捷构造函数 ──────────────────────────────────────────────

pub fn make_error(msg: impl Into<String>) -> QuackMessage {
    QuackMessage::Error(ErrorResponseMessage { message: msg.into() })
}

pub fn make_success() -> QuackMessage {
    QuackMessage::Success(SuccessResponse)
}

pub fn make_connection_request(auth_token: &str) -> QuackMessage {
    QuackMessage::ConnectionRequest(ConnectionRequestMessage {
        connection_id: String::new(),
        auth_string: auth_token.to_string(),
        client_duckdb_version: "1.0.0".to_string(),
        client_platform: std::env::consts::OS.to_string(),
        min_supported_quack_version: 1,
        max_supported_quack_version: 1,
    })
}

pub fn make_prepare_request(connection_id: &str, sql: &str) -> QuackMessage {
    QuackMessage::PrepareRequest(PrepareRequestMessage {
        connection_id: connection_id.to_string(),
        client_query_id: None,
        sql_query: sql.to_string(),
    })
}

pub fn make_fetch_request(connection_id: &str, uuid: (i64, u64)) -> QuackMessage {
    QuackMessage::FetchRequest(FetchRequestMessage {
        connection_id: connection_id.to_string(),
        client_query_id: None,
        uuid,
    })
}

pub fn make_disconnect(connection_id: &str) -> QuackMessage {
    QuackMessage::Disconnect(DisconnectMessage {
        connection_id: connection_id.to_string(),
    })
}
