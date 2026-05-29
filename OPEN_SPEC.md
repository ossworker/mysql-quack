# Quack Protocol Open Specification

## 1. 概述

Quack 协议是 mysql-quack 项目定义的 DuckDB 远程访问二进制协议。它运行在 HTTP 之上，使用自定义二进制消息格式进行客户端与服务端之间的通信。

## 2. 传输层

- **协议**: HTTP/1.1 POST
- **Content-Type**: `application/vnd.duckdb`
- **端点**: `http://{host}:{port}/quack`
- **认证**: 通过 URI 查询参数 `?token=xxx` 或 DuckDB Secret 提供

## 3. URI 格式

```
quack://[host][:port][?token=xxx]
quack:[host][:port][?token=xxx]
```

| 组件 | 说明 |
|------|------|
| `host` | 服务器地址，默认 `localhost` |
| `port` | 服务器端口，默认 `9494` |
| `token` | 认证令牌，服务端通过 `quack.token` 配置 |

## 4. 消息格式

所有消息采用统一的二进制帧结构：

```
Message = HeaderBlock BodyBlock
Block   = [payload_length: u32 LE] [payload: bytes]
```

### 4.1 Header Block

Header 包含消息的元数据，每个字段格式为 `[field_id: u32 LE][value_bytes]`：

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `type` | u8 | 消息类型（见 MessageType 枚举） |
| 2 | `connection_id` | string | 连接标识符 |
| 3 | `client_query_id` | optional u64 | 客户端查询 ID（`0xFFFFFFFFFFFFFFFF` 表示 None） |

### 4.2 基础类型编码

| 类型 | 编码 |
|------|------|
| u8 / i8 | 1 byte |
| u16 / i16 | 2 bytes LE |
| u32 / i32 | 4 bytes LE |
| u64 / i64 | 8 bytes LE |
| bool | u8（1=true, 0=false） |
| string | [len: u32 LE][utf8 bytes] |
| optional u64 | [u64 LE]，`u64::MAX` 表示 None |
| hugeint | [high: i64 LE][low: u64 LE] |

### 4.3 MessageType 枚举

| 值 | 名称 | 方向 | 说明 |
|----|------|------|------|
| 0 | Invalid | - | 保留 |
| 1 | ConnectionRequest | Client → Server | 建立连接 |
| 2 | ConnectionResponse | Server → Client | 连接响应 |
| 3 | PrepareRequest | Client → Server | 执行 SQL 查询/语句 |
| 4 | PrepareResponse | Server → Client | 查询结果（首批数据） |
| 7 | FetchRequest | Client → Server | 拉取剩余数据 |
| 8 | FetchResponse | Server → Client | 分批数据 |
| 9 | AppendRequest | Client → Server | 批量写入数据 |
| 10 | SuccessResponse | Server → Client | 操作成功（无数据） |
| 11 | DisconnectMessage | Client → Server | 断开连接 |
| 100 | ErrorResponse | Server → Client | 错误信息 |

## 5. 消息详情

### 5.1 ConnectionRequest (type=1)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `auth_string` | string | 认证令牌 |
| 2 | `client_duckdb_version` | string | 客户端 DuckDB 版本 |
| 3 | `client_platform` | string | 客户端平台 |
| 4 | `min_supported_quack_version` | u64 | 最小支持的协议版本 |
| 5 | `max_supported_quack_version` | u64 | 最大支持的协议版本 |

### 5.2 ConnectionResponse (type=2)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `server_duckdb_version` | string | 服务端 DuckDB 版本 |
| 2 | `server_platform` | string | 服务端平台 |
| 3 | `quack_version` | u64 | 实际协商的协议版本 |

### 5.3 PrepareRequest (type=3)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `sql_query` | string | 要执行的 SQL 语句 |

**行为：**
- 对于 `SELECT` / `SHOW` / `DESCRIBE` 等返回结果集的查询，服务端返回 `PrepareResponse`
- 对于 `CREATE` / `INSERT` / `UPDATE` 等 DDL/DML，服务端返回空的 `PrepareResponse`（列类型和名称均为空列表）

### 5.4 PrepareResponse (type=4)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `result_types` | type_list | 列类型列表 |
| 2 | `result_names` | string_list | 列名列表 |
| 3 | `needs_more_fetch` | bool | 是否还有更多数据需 FETCH |
| 4 | `chunks` | chunk_list | 首批 DataChunk |
| 5 | `result_uuid` | hugeint | 结果 UUID（用于后续 FETCH） |

**type_list 编码：**
```
[count: u32 LE] [type_id: u8]...
```

**chunk_list 编码：**
```
[count: u32 LE] [chunk_len: u32 LE][chunk_data]...
```

### 5.5 FetchRequest (type=7)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `uuid` | hugeint | 要拉取的结果 UUID |

### 5.6 FetchResponse (type=8)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `chunks` | chunk_list | 数据块列表 |
| 2 | `batch_index` | optional u64 | 批次索引 |

### 5.7 AppendRequest (type=9)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `schema_name` | string | 目标 schema |
| 2 | `table_name` | string | 目标表名 |
| 3 | `chunk_data` | bytes | 序列化的 DataChunk |

### 5.8 ErrorResponse (type=100)

**Body 字段：**

| Field ID | 名称 | 类型 | 说明 |
|----------|------|------|------|
| 1 | `message` | string | 错误描述 |

## 6. DataChunk 编码

```
[row_count: u32 LE]
[col_count: u32 LE]
[Column 0 values...]
[Column 1 values...]
...
```

每个值编码：
```
[is_valid: u8]  // 0 = NULL, 1 = 有值
[ value_bytes ] // 根据列类型决定（见 4.2 基础类型编码）
```

## 7. LogicalTypeId 映射

| 值 | 名称 | Rust 类型 | Java JDBC 类型 |
|----|------|-----------|----------------|
| 1 | Boolean | bool | BOOLEAN |
| 2 | Tinyint | i8 | TINYINT |
| 3 | Smallint | i16 | SMALLINT |
| 4 | Integer | i32 | INTEGER |
| 5 | Bigint | i64 | BIGINT |
| 6 | UTinyint | u8 | SMALLINT |
| 7 | USmallint | u16 | INTEGER |
| 8 | UInteger | u32 | BIGINT |
| 9 | UBigint | u64 | BIGINT |
| 10 | Float | f32 | FLOAT |
| 11 | Double | f64 | DOUBLE |
| 12 | Timestamp | i64 | TIMESTAMP |
| 13 | Date | i64 | DATE |
| 14 | Time | i64 | TIME |
| 16 | Hugeint | i128 | BIGINT (low) |
| 17 | Varchar | String | VARCHAR |
| 18 | Blob | Vec<u8> | BLOB |
| 19 | Decimal | f64 | DECIMAL |
| 101 | Json | String | VARCHAR |
| 102 | Uuid | (i64, u64) | VARCHAR |

## 8. 通信流程

### 8.1 查询流程

```
Client                              Server
  | ---- ConnectionRequest ---------> |
  | <--- ConnectionResponse --------- |
  | ---- PrepareRequest (SQL) ------> |
  | <--- PrepareResponse (chunks) --- |
  | ---- FetchRequest (uuid) -------> |  // if needs_more_fetch
  | <--- FetchResponse (chunks) ----- |  // repeat until empty
  | ---- DisconnectMessage ---------> |
```

### 8.2 写入流程

```
Client                              Server
  | ---- ConnectionRequest ---------> |
  | <--- ConnectionResponse --------- |
  | ---- AppendRequest (chunk) -----> |
  | <--- SuccessResponse ------------ |
  | ---- DisconnectMessage ---------> |
```

## 9. 服务端 REST API（Spring Boot）

| 方法 | 路径 | 说明 |
|------|------|------|
| GET | `/api/v1/health` | 健康检查 |
| POST | `/api/v1/query` | 执行查询（返回结果集） |
| POST | `/api/v1/execute` | 执行 DDL/DML |
| GET | `/api/v1/tables` | 列出所有表 |
| GET | `/api/v1/tables/{name}/schema` | 获取表结构 |
| POST | `/quack` | Quack 协议主入口 |

## 10. 版本兼容性

- 当前协议版本: `1`
- 客户端发送 `min_supported_quack_version` 和 `max_supported_quack_version`
- 服务端选择双方交集的最新版本返回
- 无交集时返回 ErrorResponse
