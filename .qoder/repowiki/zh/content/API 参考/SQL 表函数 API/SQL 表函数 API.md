# SQL 表函数 API

<cite>
**本文档引用的文件**
- [src/lib.rs](file://src/lib.rs)
- [src/scan.rs](file://src/scan.rs)
- [src/attach.rs](file://src/attach.rs)
- [src/server.rs](file://src/server.rs)
- [src/client.rs](file://src/client.rs)
- [src/ffi.rs](file://src/ffi.rs)
- [src/message.rs](file://src/message.rs)
- [src/uri.rs](file://src/uri.rs)
- [src/storage/catalog.rs](file://src/storage/catalog.rs)
- [test/sql/quack.test](file://test/sql/quack.test)
- [Cargo.toml](file://Cargo.toml)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排除指南](#故障排除指南)
9. [结论](#结论)
10. [附录](#附录)

## 简介
本文件系统性地记录 DuckDB 扩展中的 SQL 表函数 API，涵盖以下函数的完整调用规范：
- quack_query(uri, sql)
- quack_serve([uri := 'quack:localhost'], [token])
- quack_stop(uri)
- quack_server_list()
- quack_attach(uri, [alias])
- quack_detach(alias)

内容包括参数说明、返回值格式、使用示例、错误处理、类型转换、结果集结构与性能考量，并提供多种实际 SQL 使用场景。

## 项目结构
该项目采用 Rust 实现，通过 DuckDB 的可加载表函数（VTab）机制注册表函数，并通过 HTTP 协议与服务端交互。核心模块如下：
- 扩展入口与函数注册：src/lib.rs
- 查询表函数实现：src/scan.rs
- 服务器管理表函数：src/lib.rs 中的 VTab 实现
- 远程连接与消息编解码：src/client.rs、src/message.rs
- 服务器端执行与 HTTP 服务：src/server.rs
- 远程目录元数据与 ATTACH 支持：src/attach.rs、src/storage/catalog.rs
- FFI 桥接（与 C++ StorageExtension 交互）：src/ffi.rs
- URI 解析工具：src/uri.rs

```mermaid
graph TB
A["DuckDB 引擎"] --> B["Rust 扩展入口<br/>src/lib.rs"]
B --> C["表函数实现<br/>quack_query / attach / serve / stop / list"]
C --> D["客户端连接<br/>src/client.rs"]
D --> E["HTTP 服务端<br/>src/server.rs"]
E --> F["DuckDB C API 执行<br/>C API 线程"]
C --> G["FFI 桥接<br/>src/ffi.rs"]
G --> H["C++ StorageExtension<br/>Catalog/Schema/Table"]
```

**图表来源**
- [src/lib.rs:354-383](file://src/lib.rs#L354-L383)
- [src/scan.rs:84-240](file://src/scan.rs#L84-L240)
- [src/attach.rs:79-196](file://src/attach.rs#L79-L196)
- [src/server.rs:716-765](file://src/server.rs#L716-L765)
- [src/client.rs:16-59](file://src/client.rs#L16-L59)
- [src/ffi.rs:528-535](file://src/ffi.rs#L528-L535)

**章节来源**
- [src/lib.rs:354-383](file://src/lib.rs#L354-L383)
- [Cargo.toml:14-36](file://Cargo.toml#L14-L36)

## 核心组件
- quack_query：远程查询表函数，返回远端 DuckDB 查询结果。
- quack_serve：启动 HTTP 服务器，返回监听地址、URL 与认证令牌。
- quack_stop：停止指定 URI 的服务器。
- quack_server_list：列出当前活跃服务器及其连接数。
- quack_attach：将远程 DuckDB 的模式与表映射为本地视图，支持别名。
- quack_detach：删除本地别名模式及视图。

**章节来源**
- [src/lib.rs:47-163](file://src/lib.rs#L47-L163)
- [src/lib.rs:165-226](file://src/lib.rs#L165-L226)
- [src/lib.rs:228-308](file://src/lib.rs#L228-L308)
- [src/scan.rs:84-240](file://src/scan.rs#L84-L240)
- [src/attach.rs:79-282](file://src/attach.rs#L79-L282)

## 架构总览
下图展示了 SQL 表函数调用到服务端执行的整体流程，包括客户端、消息编解码、HTTP 传输与服务端执行。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 引擎"
participant Ext as "Rust 扩展<br/>src/lib.rs"
participant TF as "表函数实现<br/>src/scan.rs / src/attach.rs"
participant Cli as "客户端<br/>src/client.rs"
participant Srv as "HTTP 服务端<br/>src/server.rs"
DuckDB->>Ext : 调用表函数
Ext->>TF : 绑定/初始化/执行
TF->>Cli : 建立连接/发送请求
Cli->>Srv : HTTP POST /quack
Srv->>Srv : 解析消息/路由处理
Srv-->>Cli : 返回结果/分批数据
Cli-->>TF : 返回响应
TF-->>DuckDB : 写入结果集
```

**图表来源**
- [src/scan.rs:148-232](file://src/scan.rs#L148-L232)
- [src/client.rs:22-58](file://src/client.rs#L22-L58)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)

## 详细组件分析

### quack_query(uri, sql)
- 功能：在远端 DuckDB 执行 SQL 并返回结果。
- 参数
  - uri: VARCHAR，格式为 quack:host:port，支持查询字符串 ?token=xxx；若未提供 token，需要通过 DuckDB Secret 提供。
  - sql: VARCHAR，待执行的 SQL。
- 返回列：根据远端查询结果动态生成，列名与类型来自远端。
- 调用流程
  - 解析 URI，提取 token。
  - 建立到远端的连接，发送 PREPARE 请求。
  - 首批 DataChunk 直接返回；若 needs_more_fetch 为真，则后续通过 FETCH 请求拉取。
- 错误处理
  - URI 格式无效、无 token、连接失败、PREPARE/FETCH 失败、类型不匹配等均会返回错误。
- 性能要点
  - 采用分批传输（默认每批最多若干 DataChunk），减少单次网络负载。
  - 使用 FlatVector 直写输出，降低拷贝成本。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 引擎"
participant TF as "QuackQueryVTab<br/>src/scan.rs"
participant Cli as "QuackClient<br/>src/client.rs"
participant Srv as "QuackServer<br/>src/server.rs"
DuckDB->>TF : bind(parameters)
TF->>TF : 解析URI/提取token
TF->>Cli : connect_to_server()
Cli->>Srv : PREPARE_REQUEST
Srv-->>Cli : PREPARE_RESPONSE(含首批chunks)
Cli-->>TF : 返回结果
TF-->>DuckDB : 写入首批数据
DuckDB->>TF : 下一批请求
TF->>Cli : FETCH_REQUEST(uuid)
Cli-->>TF : 返回数据或结束
```

**图表来源**
- [src/scan.rs:88-138](file://src/scan.rs#L88-L138)
- [src/scan.rs:148-232](file://src/scan.rs#L148-L232)
- [src/client.rs:22-58](file://src/client.rs#L22-L58)
- [src/server.rs:273-348](file://src/server.rs#L273-L348)

**章节来源**
- [src/scan.rs:84-240](file://src/scan.rs#L84-L240)
- [src/uri.rs:24-125](file://src/uri.rs#L24-L125)
- [src/client.rs:16-59](file://src/client.rs#L16-L59)
- [src/server.rs:273-348](file://src/server.rs#L273-L348)

### quack_serve([uri := 'quack:localhost'], [token])
- 功能：启动本地 HTTP 服务器，用于接收远程查询请求。
- 参数
  - uri: 可选具名参数，VARCHAR，默认 quack:localhost。
  - token: 可选具名参数，VARCHAR，用于服务端鉴权。
- 返回列
  - listen_uri: VARCHAR，原始监听 URI。
  - listen_url: VARCHAR，HTTP/HTTPS URL。
  - auth_token: VARCHAR，生成的鉴权令牌。
- 调用流程
  - 仅通过具名参数传入 uri/token；位置参数强制为空。
  - 校验是否已存在相同 canonical_uri 的服务；若不存在则启动并注册到全局服务器表。
- 错误处理
  - URI 无效、重复启动、启动失败等。
- 性能要点
  - 服务器启动后，使用 Tokio 运行时处理并发请求；连接池复用内部 DuckDB 连接。

```mermaid
flowchart TD
Start(["调用 quack_serve"]) --> Parse["解析具名参数<br/>uri / token"]
Parse --> Validate["校验 token 长度"]
Validate --> CheckDup{"是否已存在相同 URI 服务？"}
CheckDup --> |是| Err["返回错误：服务已存在"]
CheckDup --> |否| StartSrv["启动 HttpQuackServer"]
StartSrv --> Reg["注册到全局服务器表"]
Reg --> Out["返回 listen_uri / listen_url / auth_token"]
```

**图表来源**
- [src/lib.rs:72-91](file://src/lib.rs#L72-L91)
- [src/lib.rs:130-163](file://src/lib.rs#L130-L163)
- [src/server.rs:722-765](file://src/server.rs#L722-L765)

**章节来源**
- [src/lib.rs:47-163](file://src/lib.rs#L47-L163)
- [src/server.rs:162-206](file://src/server.rs#L162-L206)

### quack_stop(uri)
- 功能：停止指定 URI 的服务器。
- 参数
  - uri: VARCHAR，目标服务器 URI。
- 返回列
  - status: VARCHAR，状态描述。
- 调用流程
  - 解析 URI，查找全局服务器表；若存在则停止接受新连接并移除。
- 错误处理
  - 未找到对应服务器时返回相应提示。

```mermaid
flowchart TD
Start(["调用 quack_stop"]) --> Parse["解析 uri"]
Parse --> Find{"全局表中是否存在该 URI？"}
Find --> |否| RetNotFound["返回：未找到服务器"]
Find --> |是| Stop["停止接受连接并移除"]
Stop --> RetOk["返回：已停止"]
```

**图表来源**
- [src/lib.rs:180-226](file://src/lib.rs#L180-L226)

**章节来源**
- [src/lib.rs:165-226](file://src/lib.rs#L165-L226)

### quack_server_list()
- 功能：列出当前所有活跃服务器。
- 返回列
  - listen_uri: VARCHAR
  - listen_url: VARCHAR
  - host: VARCHAR
  - port: USMALLINT
  - active_connections: UBIGINT
- 调用流程
  - 仅一次输出，快照当前服务器状态。
- 错误处理
  - 无特殊错误路径，返回空表表示无活跃服务。

```mermaid
flowchart TD
Start(["调用 quack_server_list"]) --> Snapshot["遍历全局服务器表"]
Snapshot --> Build["构建行：uri / url / host / port / 连接数"]
Build --> Out["返回结果集"]
```

**图表来源**
- [src/lib.rs:239-308](file://src/lib.rs#L239-L308)

**章节来源**
- [src/lib.rs:228-308](file://src/lib.rs#L228-L308)

### quack_attach(uri, [alias])
- 功能：将远程 DuckDB 的模式与表映射为本地视图，便于 FROM alias.table 的查询。
- 参数
  - uri: VARCHAR，远程 URI，必须包含 token。
  - alias: 可选具名参数，VARCHAR，默认 'quack_remote'。
- 返回列
  - schema_name: VARCHAR
  - table_name: VARCHAR
  - local_view: VARCHAR
  - status: VARCHAR
- 调用流程
  - 连接远端获取 Catalog（模式/表/列信息）。
  - 创建本地 schema（若不存在）。
  - 为每个表创建本地视图，指向 quack_query(uri, inner_sql)。
- 错误处理
  - URI 缺少 token、DDL 执行失败、视图创建失败等。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 引擎"
participant TF as "QuackAttachVTab<br/>src/attach.rs"
participant Cat as "QuackCatalog<br/>src/storage/catalog.rs"
participant Exec as "DDL 执行器"
DuckDB->>TF : bind(parameters)
TF->>Cat : connect(uri, token)
Cat-->>TF : 返回 Catalog
TF->>Exec : CREATE SCHEMA IF NOT EXISTS alias
TF->>Exec : CREATE OR REPLACE VIEW alias.local_view AS SELECT * FROM quack_query(...)
TF-->>DuckDB : 输出映射结果
```

**图表来源**
- [src/attach.rs:83-196](file://src/attach.rs#L83-L196)
- [src/storage/catalog.rs:34-125](file://src/storage/catalog.rs#L34-L125)

**章节来源**
- [src/attach.rs:62-282](file://src/attach.rs#L62-L282)
- [src/storage/catalog.rs:34-176](file://src/storage/catalog.rs#L34-L176)

### quack_detach(alias)
- 功能：删除本地别名模式及视图。
- 参数
  - alias: VARCHAR，目标别名。
- 返回列
  - status: VARCHAR，状态描述。
- 调用流程
  - 执行 DROP SCHEMA IF EXISTS alias CASCADE。
- 错误处理
  - 删除失败返回错误信息。

**章节来源**
- [src/attach.rs:224-282](file://src/attach.rs#L224-L282)

## 依赖关系分析
- 扩展入口通过 register_table_function 注册各表函数。
- quack_query 依赖客户端与消息编解码模块。
- 服务器管理函数依赖全局服务器表与 HttpQuackServer。
- ATTACH 依赖 Catalog 与 DDL 执行器。
- FFI 桥接用于与 C++ StorageExtension 交互。

```mermaid
graph LR
Lib["src/lib.rs"] --> Scan["src/scan.rs"]
Lib --> Attach["src/attach.rs"]
Lib --> Serve["src/server.rs"]
Scan --> Client["src/client.rs"]
Scan --> Msg["src/message.rs"]
Attach --> Cat["src/storage/catalog.rs"]
Serve --> Msg
Lib --> FFI["src/ffi.rs"]
```

**图表来源**
- [src/lib.rs:354-383](file://src/lib.rs#L354-L383)
- [src/scan.rs:17-21](file://src/scan.rs#L17-L21)
- [src/attach.rs:17-20](file://src/attach.rs#L17-L20)
- [src/server.rs:14-20](file://src/server.rs#L14-L20)
- [src/ffi.rs:13-16](file://src/ffi.rs#L13-L16)

**章节来源**
- [src/lib.rs:354-383](file://src/lib.rs#L354-L383)

## 性能考量
- 分批传输：服务端默认按固定批次分发 DataChunk，客户端按需 FETCH，避免一次性大结果导致内存压力。
- 连接池：服务端使用连接池，避免跨线程创建 DuckDB 连接的限制，提高并发吞吐。
- 类型直写：输出列使用 FlatVector 直写，减少中间拷贝。
- HTTP 缓存：客户端连接对象可复用，降低握手开销。
- URI 解析与鉴权：在 bind 阶段尽早失败，避免无效请求进入执行阶段。

[本节为通用指导，无需特定文件来源]

## 故障排除指南
- 无 token
  - 现象：quack_query 报错“未找到认证令牌”。
  - 处理：在 URI 中添加 ?token=xxx，或配置 DuckDB Secret。
- 服务器已存在
  - 现象：quack_serve 报错“该地址的服务已存在”。
  - 处理：停止旧服务后再启动，或更换端口。
- 连接失败
  - 现象：quack_query 或 attach 报错“连接失败”。
  - 处理：检查 URI 格式、网络连通性、服务端 token。
- 版本不兼容
  - 现象：服务端提示“不支持的 Quack 版本”。
  - 处理：确保客户端与服务端版本一致。
- DDL 失败
  - 现象：quack_attach 创建视图失败。
  - 处理：检查权限、schema 名称冲突、SQL 语法。

**章节来源**
- [src/scan.rs:104-107](file://src/scan.rs#L104-L107)
- [src/lib.rs:140-144](file://src/lib.rs#L140-L144)
- [src/server.rs:244-251](file://src/server.rs#L244-L251)
- [src/attach.rs:137-148](file://src/attach.rs#L137-L148)

## 结论
本扩展通过一组表函数实现了 DuckDB 的远程查询、服务器管理与目录映射能力。其设计遵循 DuckDB VTab 规范，结合 HTTP 协议与消息编解码，提供了稳定、可扩展的分布式查询与管理能力。开发者可通过统一的 SQL 接口完成远程查询、服务启停与目录挂载，满足多样化的使用场景。

[本节为总结性内容，无需特定文件来源]

## 附录

### SQL 使用示例
- 启动本地服务器并获取监听信息
  - 示例：SELECT listen_uri, listen_url IS NOT NULL, length(auth_token) > 0 FROM quack_serve();
- 停止服务器
  - 示例：SELECT status FROM quack_stop('quack:localhost:4242');
- 列出活跃服务器
  - 示例：SELECT * FROM quack_server_list();
- 远程查询
  - 示例：SELECT * FROM quack_query('quack:localhost:9494?token=xxx', 'SELECT 1+1');
- 远程目录映射
  - 示例：SELECT * FROM quack_attach('quack:localhost:9494?token=xxx', alias := 'remote');
  - 查询：SELECT * FROM remote.schema.table;
- 取消映射
  - 示例：SELECT status FROM quack_detach('remote');

**章节来源**
- [test/sql/quack.test:6-21](file://test/sql/quack.test#L6-L21)
- [src/lib.rs:47-163](file://src/lib.rs#L47-L163)
- [src/attach.rs:79-196](file://src/attach.rs#L79-L196)

### 参数与返回值对照表
- quack_query(uri, sql)
  - 参数：uri(VARCHAR)、sql(VARCHAR)
  - 返回：动态列（由远端查询决定）
- quack_serve([uri], [token])
  - 参数：uri(VARCHAR, 可选)、token(VARCHAR, 可选)
  - 返回：listen_uri(VARCHAR)、listen_url(VARCHAR)、auth_token(VARCHAR)
- quack_stop(uri)
  - 参数：uri(VARCHAR)
  - 返回：status(VARCHAR)
- quack_server_list()
  - 参数：无
  - 返回：listen_uri(VARCHAR)、listen_url(VARCHAR)、host(VARCHAR)、port(USMALLINT)、active_connections(UBIGINT)
- quack_attach(uri, [alias])
  - 参数：uri(VARCHAR)、alias(VARCHAR, 可选)
  - 返回：schema_name(VARCHAR)、table_name(VARCHAR)、local_view(VARCHAR)、status(VARCHAR)
- quack_detach(alias)
  - 参数：alias(VARCHAR)
  - 返回：status(VARCHAR)

**章节来源**
- [src/scan.rs:234-239](file://src/scan.rs#L234-L239)
- [src/lib.rs:84-86](file://src/lib.rs#L84-L86)
- [src/lib.rs:182](file://src/lib.rs#L182)
- [src/lib.rs:240-247](file://src/lib.rs#L240-L247)
- [src/attach.rs:104-107](file://src/attach.rs#L104-L107)
- [src/attach.rs:245](file://src/attach.rs#L245)