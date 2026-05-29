# API 参考

<cite>
**本文引用的文件**
- [src/lib.rs](file://src/lib.rs)
- [src/ffi.rs](file://src/ffi.rs)
- [src/scan.rs](file://src/scan.rs)
- [src/attach.rs](file://src/attach.rs)
- [src/server.rs](file://src/server.rs)
- [src/message.rs](file://src/message.rs)
- [src/uri.rs](file://src/uri.rs)
- [cpp/src/quack_ffi.hpp](file://cpp/src/quack_ffi.hpp)
- [Cargo.toml](file://Cargo.toml)
- [test/sql/quack.test](file://test/sql/quack.test)
- [spring-boot-server/src/main/java/com/quack/server/controller/QueryController.java](file://spring-boot-server/src/main/java/com/quack/server/controller/QueryController.java)
- [spring-boot-server/src/main/java/com/quack/server/model/QueryRequest.java](file://spring-boot-server/src/main/java/com/quack/server/model/QueryRequest.java)
- [spring-boot-server/src/main/resources/application.yml](file://spring-boot-server/src/main/resources/application.yml)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录](#附录)

## 简介
本文件为 MySQL Quack 的完整 API 参考文档，涵盖以下内容：
- SQL 表函数接口：quack_query()、quack_serve()、quack_stop()、quack_server_list()、quack_attach()、quack_detach()
- HTTP REST API：POST /quack 的消息协议与请求/响应模式
- C API 接口：Rust 与 C++ 之间的 FFI 函数签名与参数说明
- URI 规范与认证机制
- 错误码与返回值格式
- 使用示例与最佳实践

## 项目结构
Quack 由 Rust 实现核心逻辑，并通过 DuckDB 加载的可加载扩展暴露 SQL 接口；同时提供 HTTP 服务端与客户端，以及与 C++ 的 FFI 桥接。

```mermaid
graph TB
subgraph "DuckDB 扩展层"
L["src/lib.rs<br/>注册表函数与入口"]
S["src/scan.rs<br/>quack_query 表函数"]
A["src/attach.rs<br/>ATTACH/Detach 表函数"]
end
subgraph "协议与消息"
M["src/message.rs<br/>消息编解码"]
U["src/uri.rs<br/>URI 解析"]
end
subgraph "HTTP 服务端"
SVR["src/server.rs<br/>Axum HTTP 服务"]
end
subgraph "C API 桥接"
FFI["src/ffi.rs<br/>Rust FFI"]
CPP["cpp/src/quack_ffi.hpp<br/>C++ FFI 声明"]
end
L --> S
L --> A
S --> M
A --> U
SVR --> M
FFI --> M
FFI --> U
CPP --> FFI
```

**图表来源**
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)
- [src/scan.rs:82-240](file://src/scan.rs#L82-L240)
- [src/attach.rs:77-196](file://src/attach.rs#L77-L196)
- [src/message.rs:19-69](file://src/message.rs#L19-L69)
- [src/uri.rs:17-125](file://src/uri.rs#L17-L125)
- [src/server.rs:716-838](file://src/server.rs#L716-L838)
- [src/ffi.rs:61-535](file://src/ffi.rs#L61-L535)
- [cpp/src/quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)

**章节来源**
- [src/lib.rs:11-46](file://src/lib.rs#L11-L46)
- [Cargo.toml:6-36](file://Cargo.toml#L6-L36)

## 核心组件
- SQL 表函数注册与入口：在扩展初始化时注册 quack_query、quack_serve、quack_stop、quack_server_list、quack_attach、quack_detach。
- HTTP 服务端：基于 Axum 提供 /quack 端点，采用二进制消息协议。
- 消息协议：定义消息类型、头部字段、数据块与序列化格式。
- URI 解析：统一解析 quack: 主机:端口?token=... 格式。
- C API 桥接：提供目录元数据与扫描结果的 FFI 接口，以及 StorageExtension 注册。

**章节来源**
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)
- [src/server.rs:22-206](file://src/server.rs#L22-L206)
- [src/message.rs:19-33](file://src/message.rs#L19-L33)
- [src/uri.rs:17-125](file://src/uri.rs#L17-L125)
- [src/ffi.rs:61-535](file://src/ffi.rs#L61-L535)

## 架构总览
Quack 的整体交互流程如下：

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 引擎"
participant Ext as "Quack 扩展(SQL)"
participant HTTP as "HTTP 服务端"
participant Proto as "消息协议"
participant DB as "后端存储"
DuckDB->>Ext : 调用表函数(如 quack_query)
Ext->>Proto : 构造 PREPARE 请求
Ext->>HTTP : 发送二进制消息
HTTP->>Proto : 解码消息
HTTP->>DB : 执行 SQL(或插入数据)
DB-->>HTTP : 返回列类型/列名/数据块
HTTP->>Proto : 编码 PREPARE 响应
HTTP-->>Ext : 返回二进制响应
Ext->>DuckDB : 流式输出数据块
```

**图表来源**
- [src/scan.rs:88-138](file://src/scan.rs#L88-L138)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)
- [src/message.rs:673-779](file://src/message.rs#L673-L779)

## 详细组件分析

### SQL 表函数 API

#### quack_query(uri VARCHAR, sql VARCHAR)
- 功能：在远程 DuckDB 上执行 SQL 并流式返回结果。
- 参数
  - uri: 远程服务 URI，格式为 quack:主机:端口?token=...
  - sql: 待执行的 SQL
- 返回：动态列，列名与类型来自远端查询结果
- 认证：必须在 URI 中提供 token
- 错误：当 URI 无效、无 token、连接失败、PREPARE/FETCH 失败时返回错误
- 示例
  - 成功：SELECT * FROM quack_query('quack:example.com:9494?token=xxx', 'SELECT 1')
  - 失败：缺少 token 或无效 URI

**章节来源**
- [src/scan.rs:88-138](file://src/scan.rs#L88-L138)
- [src/scan.rs:148-232](file://src/scan.rs#L148-L232)
- [test/sql/quack.test:13-15](file://test/sql/quack.test#L13-L15)

#### quack_serve([uri := 'quack:localhost'])
- 功能：启动本地 HTTP 服务端，返回监听地址、访问 URL 与认证 token。
- 参数
  - uri: 可选，监听地址，默认 quack:localhost
  - token: 可选具名参数，未提供则自动生成
- 返回：listen_uri、listen_url、auth_token
- 并发：同一地址仅允许一个服务实例
- 示例
  - SELECT * FROM quack_serve()
  - SELECT * FROM quack_serve(uri := 'quack:0.0.0.0:9999', token := 'secret')

**章节来源**
- [src/lib.rs:68-163](file://src/lib.rs#L68-L163)
- [src/lib.rs:355-358](file://src/lib.rs#L355-L358)

#### quack_stop(uri VARCHAR)
- 功能：停止指定地址的 HTTP 服务端。
- 参数：uri 监听地址
- 返回：状态字符串
- 示例：SELECT * FROM quack_stop('quack:localhost:9494')

**章节来源**
- [src/lib.rs:174-226](file://src/lib.rs#L174-L226)
- [src/lib.rs:360-361](file://src/lib.rs#L360-L361)

#### quack_server_list()
- 功能：列出当前活跃的 HTTP 服务端实例。
- 返回：listen_uri、listen_url、host、port、active_connections
- 示例：SELECT * FROM quack_server_list()

**章节来源**
- [src/lib.rs:235-308](file://src/lib.rs#L235-L308)
- [src/lib.rs:363-364](file://src/lib.rs#L363-L364)

#### quack_attach(uri VARCHAR, [alias VARCHAR])
- 功能：将远程 DuckDB 的表通过视图映射到本地 schema，实现 FROM alias.table 的查询。
- 参数
  - uri: 远程服务 URI，要求包含 token
  - alias: 可选别名，默认 quack_remote
- 返回：schema_name、table_name、local_view、status
- 注意：若同名表存在于多个 schema，本地视图名会加上前缀避免冲突
- 示例：SELECT * FROM quack_attach('quack:example.com:9494?token=xxx', alias := 'remote')

**章节来源**
- [src/attach.rs:79-196](file://src/attach.rs#L79-L196)
- [src/attach.rs:198-222](file://src/attach.rs#L198-L222)

#### quack_detach(alias VARCHAR)
- 功能：删除本地 schema 及其视图。
- 参数：alias
- 返回：status
- 示例：SELECT * FROM quack_detach('remote')

**章节来源**
- [src/attach.rs:239-282](file://src/attach.rs#L239-L282)

### HTTP REST API

#### 端点：POST /quack
- Content-Type: application/vnd.duckdb
- CORS：允许任意来源与方法
- 请求体：二进制消息（见“消息协议”）
- 响应体：二进制消息（见“消息协议”）

```mermaid
sequenceDiagram
participant Client as "客户端"
participant Axum as "Axum 路由"
participant Handler as "消息处理器"
participant Codec as "消息编解码"
participant State as "服务状态"
Client->>Axum : POST /quack (二进制)
Axum->>Handler : 调用处理函数
Handler->>Codec : 解码请求
Codec-->>Handler : QuackMessage
Handler->>State : 执行 PREPARE/FETCH/APPEND/CONNECT/DISCONNECT
State-->>Handler : 响应消息
Handler->>Codec : 编码响应
Codec-->>Axum : 二进制响应
Axum-->>Client : 200 OK + application/vnd.duckdb
```

**图表来源**
- [src/server.rs:803-838](file://src/server.rs#L803-L838)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)
- [src/message.rs:673-779](file://src/message.rs#L673-L779)

**章节来源**
- [src/server.rs:803-838](file://src/server.rs#L803-L838)

### 消息协议与数据结构

#### 消息类型
- CONNECTION_REQUEST / RESPONSE
- PREPARE_REQUEST / RESPONSE
- FETCH_REQUEST / RESPONSE
- APPEND_REQUEST
- SUCCESS_RESPONSE
- DISCONNECT_MESSAGE
- ERROR_RESPONSE

**章节来源**
- [src/message.rs:19-68](file://src/message.rs#L19-L68)

#### 头部字段
- type: u8
- connection_id: string
- client_query_id: optional u64

**章节来源**
- [src/message.rs:180-185](file://src/message.rs#L180-L185)

#### 数据块 DataChunk
- columns: 每列的值向量
- row_count: 行数

**章节来源**
- [src/message.rs:163-176](file://src/message.rs#L163-L176)

#### 编解码规则
- 每个消息包含 Header 块与 Body 块
- 每块格式：[4字节长度][payload]
- payload 内字段：[field_id: u32][value bytes]
- 字符串：[长度: u32][UTF-8 字节]
- 可选 u64：[has_value: u8][u64 或 0xFFFFFFFFFFFFFFFF]

**章节来源**
- [src/message.rs:305-416](file://src/message.rs#L305-L416)

### C API 接口

#### 目录元数据 FFI
- quack_ffi_get_catalog(uri)
  - 输入：C 字符串 URI
  - 返回：QuackFFICatalog*（空指针表示失败）
- quack_ffi_free_catalog(catalog)
- quack_ffi_catalog_schema_count(catalog)
- quack_ffi_catalog_schema_name(catalog, schema_idx)
- quack_ffi_catalog_table_count(catalog, schema_idx)
- quack_ffi_catalog_table_name(catalog, schema_idx, table_idx)
- quack_ffi_catalog_col_count(catalog, schema_idx, table_idx)
- quack_ffi_catalog_col_name(catalog, schema_idx, table_idx, col_idx)
- quack_ffi_catalog_col_type(catalog, schema_idx, table_idx, col_idx)

**章节来源**
- [src/ffi.rs:61-264](file://src/ffi.rs#L61-L264)
- [cpp/src/quack_ffi.hpp:17-44](file://cpp/src/quack_ffi.hpp#L17-L44)

#### 扫描 FFI
- quack_ffi_scan_start(uri, sql)
  - 返回：QuackScanResult*（空指针表示失败）
- quack_ffi_scan_col_count(result)
- quack_ffi_scan_col_name(result, col_idx)
- quack_ffi_scan_col_type(result, col_idx)
- quack_ffi_scan_fetch(result, max_rows, out_values, out_ownerships)
  - 返回：本次行数（0 表示结束）
- quack_ffi_scan_free(result)

**章节来源**
- [src/ffi.rs:297-524](file://src/ffi.rs#L297-L524)
- [cpp/src/quack_ffi.hpp:46-70](file://cpp/src/quack_ffi.hpp#L46-L70)

#### StorageExtension 注册
- quack_cpp_register_storage_ext(config_ptr, ext_name)
  - 作用：将 "quack" StorageExtension 注册到 DuckDB

**章节来源**
- [src/ffi.rs:526-535](file://src/ffi.rs#L526-L535)
- [cpp/src/quack_ffi.hpp:72-74](file://cpp/src/quack_ffi.hpp#L72-L74)

### URI 规范
- 格式：quack:[主机][:端口][?token=...]
- 默认端口：9494
- 支持 IPv6：quack:[::1]:9494
- http URL：根据 ssl 标志生成 http 或 https
- 令牌：必须提供 token，否则连接失败

**章节来源**
- [src/uri.rs:17-125](file://src/uri.rs#L17-L125)

### 错误码与返回值
- SQL 层错误
  - 无效 URI：bind 阶段即报错
  - 无 token：quack_query 报错
  - 连接失败：quack_serve/quack_query 报错
  - 重复服务：同一地址已存在服务
- HTTP 层错误
  - 版本不兼容：返回错误响应
  - 认证失败：返回错误响应
  - 无效连接 ID：返回错误响应
- FFI 层错误
  - 空指针输入：返回空指针或失败
  - 连接/准备失败：返回空指针或失败

**章节来源**
- [src/scan.rs:88-107](file://src/scan.rs#L88-L107)
- [src/lib.rs:135-144](file://src/lib.rs#L135-L144)
- [src/server.rs:242-262](file://src/server.rs#L242-L262)

## 依赖关系分析

```mermaid
graph LR
Lib["src/lib.rs"] --> Scan["src/scan.rs"]
Lib --> Attach["src/attach.rs"]
Scan --> Msg["src/message.rs"]
Attach --> Uri["src/uri.rs"]
Server["src/server.rs"] --> Msg
FFI["src/ffi.rs"] --> Msg
FFI --> Uri
CPP["cpp/src/quack_ffi.hpp"] --> FFI
```

**图表来源**
- [src/lib.rs:14-21](file://src/lib.rs#L14-L21)
- [src/scan.rs:17-21](file://src/scan.rs#L17-L21)
- [src/attach.rs:17-20](file://src/attach.rs#L17-L20)
- [src/server.rs:14-20](file://src/server.rs#L14-L20)
- [src/ffi.rs:13-16](file://src/ffi.rs#L13-L16)
- [cpp/src/quack_ffi.hpp:7-7](file://cpp/src/quack_ffi.hpp#L7-L7)

**章节来源**
- [Cargo.toml:14-32](file://Cargo.toml#L14-L32)

## 性能考量
- 连接池：扩展初始化时预创建连接池，避免跨线程 duckdb_connect 限制。
- 分块传输：服务端将查询结果按固定大小分块返回，客户端按需 FETCH。
- 单线程连接：每个会话拥有独立连接线程，避免并发竞争。
- C API：服务端使用 DuckDB C API 执行查询，绕过 rs RefCell 线程限制。

**章节来源**
- [src/lib.rs:337-350](file://src/lib.rs#L337-L350)
- [src/server.rs:57-84](file://src/server.rs#L57-L84)
- [src/server.rs:433-458](file://src/server.rs#L433-L458)

## 故障排查指南
- 无法连接
  - 检查 URI 格式与 token
  - 确认服务端已启动且未被占用
- 认证失败
  - 确保 token 一致且长度足够
- 查询超时或内存不足
  - 增大分块大小或减少单次行数
- 重复服务
  - 使用 quack_server_list() 查看现有实例，或使用 quack_stop() 停止后再启动

**章节来源**
- [src/uri.rs:17-125](file://src/uri.rs#L17-L125)
- [src/server.rs:200-205](file://src/server.rs#L200-L205)
- [src/lib.rs:135-144](file://src/lib.rs#L135-L144)

## 结论
本参考文档系统性地梳理了 Quack 的 SQL 表函数、HTTP 消息协议与 C API 接口，明确了参数、返回值、错误处理与使用示例。建议在生产环境中：
- 严格管理 token，避免明文泄露
- 使用 quack_server_list() 监控服务状态
- 通过分块与连接池优化大规模查询性能

## 附录

### 使用示例

- 启动服务
  - SELECT * FROM quack_serve()
- 停止服务
  - SELECT * FROM quack_stop('quack:localhost:9494')
- 查询远程数据
  - SELECT * FROM quack_query('quack:example.com:9494?token=xxx', 'SELECT 1')
- ATTACH 远程表
  - SELECT * FROM quack_attach('quack:example.com:9494?token=xxx', alias := 'remote')
  - SELECT * FROM remote.my_table

**章节来源**
- [test/sql/quack.test:13-21](file://test/sql/quack.test#L13-L21)
- [src/attach.rs:150-165](file://src/attach.rs#L150-L165)

### Spring Boot 示例（REST API）
- GET /api/v1/health
- POST /api/v1/query（请求体：{ "sql": "..." }）
- POST /api/v1/execute（请求体：{ "sql": "..." }）
- GET /api/v1/tables
- GET /api/v1/tables/{name}/schema

**章节来源**
- [spring-boot-server/src/main/java/com/quack/server/controller/QueryController.java:20-46](file://spring-boot-server/src/main/java/com/quack/server/controller/QueryController.java#L20-L46)
- [spring-boot-server/src/main/java/com/quack/server/model/QueryRequest.java:1-20](file://spring-boot-server/src/main/java/com/quack/server/model/QueryRequest.java#L1-L20)
- [spring-boot-server/src/main/resources/application.yml:26-32](file://spring-boot-server/src/main/resources/application.yml#L26-L32)