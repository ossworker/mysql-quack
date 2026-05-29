# HTTP REST API

<cite>
**本文引用的文件**
- [src/lib.rs](file://src/lib.rs)
- [src/server.rs](file://src/server.rs)
- [src/message.rs](file://src/message.rs)
- [src/uri.rs](file://src/uri.rs)
- [Cargo.toml](file://Cargo.toml)
- [spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java](file://spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java)
- [spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java](file://spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java)
- [spring-boot-server/src/main/java/com/quack/server/model/QueryRequest.java](file://spring-boot-server/src/main/java/com/quack/server/model/QueryRequest.java)
- [spring-boot-server/src/main/java/com/quack/server/model/QueryResponse.java](file://spring-boot-server/src/main/java/com/quack/server/model/QueryResponse.java)
- [test/sql/quack.test](file://test/sql/quack.test)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖分析](#依赖分析)
7. [性能考虑](#性能考虑)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录](#附录)

## 简介
本文件面向 HTTP REST API 的使用者与集成者，重点围绕 POST /quack 端点进行完整说明。内容涵盖：
- 请求/响应格式与数据结构定义
- 认证机制与安全注意事项
- 错误处理与状态码
- 消息协议的二进制格式、序列化规则与传输优化
- 使用示例（curl、HTTP 客户端实现思路、错误处理策略）
- 最佳实践与性能优化建议

## 项目结构
该仓库同时包含 Rust 实现的 DuckDB 扩展与 HTTP 服务器，以及 Spring Boot 的 Java 实现示例。与 HTTP API 直接相关的关键模块如下：
- Rust 扩展入口与表函数注册：用于启动/停止 HTTP 服务器、列出活跃服务器
- HTTP 服务器（axum）：提供 /quack 路由，承载 Quack 协议二进制消息
- 消息协议层：定义二进制消息格式、编解码规则
- URI 解析：支持 quack: 主机:端口 与查询参数 token
- Spring Boot 示例：展示如何以 HTTP 方式接入 Quack 协议

```mermaid
graph TB
subgraph "Rust 扩展"
L["lib.rs<br/>注册表函数/启动/停止/列表"]
S["server.rs<br/>HTTP 服务器(axum)/消息处理"]
M["message.rs<br/>二进制协议/编解码"]
U["uri.rs<br/>URI 解析/校验"]
end
subgraph "Spring Boot 示例"
JCtrl["QuackProtocolController.java<br/>/quack 路由"]
JMsg["QuackMessage.java<br/>消息模型"]
end
L --> S
S --> M
S --> U
JCtrl --> JMsg
```

**图表来源**
- [src/lib.rs:314-383](file://src/lib.rs#L314-L383)
- [src/server.rs:716-771](file://src/server.rs#L716-L771)
- [src/message.rs:1-120](file://src/message.rs#L1-L120)
- [src/uri.rs:1-30](file://src/uri.rs#L1-L30)
- [spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java:1-34](file://spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java#L1-L34)
- [spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java:1-60](file://spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java#L1-L60)

**章节来源**
- [src/lib.rs:314-383](file://src/lib.rs#L314-L383)
- [src/server.rs:774-837](file://src/server.rs#L774-L837)
- [src/message.rs:1-120](file://src/message.rs#L1-L120)
- [src/uri.rs:1-30](file://src/uri.rs#L1-L30)
- [spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java:1-34](file://spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java#L1-L34)
- [spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java:1-60](file://spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java#L1-L60)

## 核心组件
- HTTP 服务器（axum）
  - 路由：/quack（POST），OPTIONS 处理 CORS
  - 处理器：接收二进制请求，调用消息处理逻辑，返回 application/vnd.duckdb 响应
- 消息协议层
  - 定义消息类型、头部字段、消息体字段
  - 编解码规则：每块 4 字节长度 + 载荷；载荷内字段按 field_id + 数据顺序排列
- URI 解析与校验
  - 支持 quack:主机:端口 与查询参数 token
  - 默认端口 9494
- 扩展入口
  - 提供 quack_serve/quack_stop/quack_server_list 等表函数，用于启动/停止/列举 HTTP 服务器

**章节来源**
- [src/server.rs:774-837](file://src/server.rs#L774-L837)
- [src/message.rs:17-129](file://src/message.rs#L17-L129)
- [src/uri.rs:17-125](file://src/uri.rs#L17-L125)
- [src/lib.rs:354-383](file://src/lib.rs#L354-L383)

## 架构总览
POST /quack 的端到端流程如下：

```mermaid
sequenceDiagram
participant Client as "客户端"
participant Axum as "Axum 服务器"
participant Handler as "消息处理器"
participant Codec as "协议编解码"
participant DuckDB as "DuckDB C API"
Client->>Axum : POST /quack<br/>Content-Type : application/vnd.duckdb<br/>Body : QuackMessage(二进制)
Axum->>Handler : quack_handler()
Handler->>Codec : decode_message()
Codec-->>Handler : QuackMessage
alt 连接请求
Handler->>Handler : 校验 token/版本
Handler-->>Axum : ConnectionResponse
else 查询准备
Handler->>DuckDB : 执行 SQL
DuckDB-->>Handler : 列类型/列名/分批 DataChunk
Handler-->>Axum : PrepareResponse
else 流式拉取
Handler-->>Axum : FetchResponse(批次)
else 插入
Handler->>DuckDB : INSERT 批量
Handler-->>Axum : SuccessResponse
end
Axum->>Codec : encode_message()
Codec-->>Axum : 二进制响应
Axum-->>Client : 200 OK + application/vnd.duckdb
```

**图表来源**
- [src/server.rs:803-815](file://src/server.rs#L803-L815)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)
- [src/message.rs:672-779](file://src/message.rs#L672-L779)

**章节来源**
- [src/server.rs:803-815](file://src/server.rs#L803-L815)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)
- [src/message.rs:672-779](file://src/message.rs#L672-L779)

## 详细组件分析

### HTTP 端点：POST /quack
- 方法与路径
  - POST /quack
- 请求头
  - Content-Type: application/vnd.duckdb
  - 其他：CORS 预检 OPTIONS 已内置支持（允许任意来源/方法/头）
- 请求体
  - 二进制：QuackMessage（见“消息协议”）
- 响应头
  - Content-Type: application/vnd.duckdb
  - Access-Control-Allow-Origin: *
- 响应体
  - 二进制：QuackMessage（成功或错误）
- 状态码
  - 200 OK：成功
  - 404 Not Found：路径错误（仅 /quack 支持）
  - 500 Internal Server Error：服务器内部错误
  - 415 Unsupported Media Type：Content-Type 非 application/vnd.duckdb
  - 405 Method Not Allowed：非 POST

**章节来源**
- [src/server.rs:792-801](file://src/server.rs#L792-L801)
- [src/server.rs:803-815](file://src/server.rs#L803-L815)

### 认证机制
- 令牌生成与校验
  - 启动服务器时生成随机 token（默认）
  - 可通过具名参数 token 指定
  - 服务端对连接请求中的 auth_string 进行恒定时比较，防止时序攻击
- 安全建议
  - 使用 HTTPS（URI 支持 ssl 标志）
  - 避免在日志中打印 token
  - 限制访问来源（生产环境）

**章节来源**
- [src/lib.rs:72-90](file://src/lib.rs#L72-L90)
- [src/server.rs:200-205](file://src/server.rs#L200-L205)
- [src/server.rs:249-251](file://src/server.rs#L249-L251)

### 错误处理与状态码
- 协议层错误
  - 解码失败：返回 ErrorResponse
  - 版本不兼容：返回 ErrorResponse
  - 认证失败：返回 ErrorResponse
  - 连接不存在/已断开：返回 ErrorResponse
- HTTP 层错误
  - 404：路径错误
  - 415：Content-Type 不支持
  - 405：方法不允许
  - 500：内部异常

**章节来源**
- [src/server.rs:213-224](file://src/server.rs#L213-L224)
- [src/server.rs:244-251](file://src/server.rs#L244-L251)
- [src/server.rs:265-270](file://src/server.rs#L265-L270)
- [src/server.rs:803-815](file://src/server.rs#L803-L815)

### 消息协议与二进制格式
- 总体结构
  - Header 块 + Body 块
  - 每块：4 字节长度 + 载荷
- Header 字段
  - 1: type (u8)
  - 2: connection_id (string)
  - 3: client_query_id (optional u64)
- Body 字段（按消息类型）
  - ConnectionRequest: auth_string, client_duckdb_version, client_platform, min_supported_quack_version, max_supported_quack_version
  - ConnectionResponse: server_duckdb_version, server_platform, quack_version
  - PrepareRequest: sql_query
  - PrepareResponse: result_types[], result_names[], needs_more_fetch(bool), chunks[], result_uuid(hi, lo)
  - FetchRequest: result_uuid(hi, lo)
  - FetchResponse: chunks[], batch_index(optional)
  - AppendRequest: schema_name, table_name, chunk(bytes), col_types[]
  - SuccessResponse: 无
  - ErrorResponse: message
- 值与集合编码
  - string: [len: u32][utf8 bytes]
  - optional<u64>: [has_value: u8][u64 或 0xFFFFFFFFFFFFFFFF 表示 None]
  - bool: u8
  - 整数/浮点：LE 32/64 位
  - DataChunk: [row_count: u32][col_count: u32][列值序列化]
  - 列值序列化：[is_valid: u8][具体值]，Null 以 is_valid=0 表示

```mermaid
flowchart TD
Start(["开始"]) --> DecodeHeader["解码 Header 块"]
DecodeHeader --> ParseHeader["解析字段: type/connection_id/client_query_id"]
ParseHeader --> DecodeBody["解码 Body 块"]
DecodeBody --> Switch{"消息类型?"}
Switch --> |ConnectionRequest| ConnReq["校验 token/版本"]
Switch --> |PrepareRequest| PrepReq["执行 SQL -> 列类型/列名/分批 DataChunk"]
Switch --> |FetchRequest| FetchReq["返回下一批 DataChunk"]
Switch --> |AppendRequest| AppendReq["INSERT 批量"]
Switch --> |Disconnect| Disc["断开连接"]
ConnReq --> EncodeResp["编码响应(二进制)"]
PrepReq --> EncodeResp
FetchReq --> EncodeResp
AppendReq --> EncodeResp
Disc --> EncodeResp
EncodeResp --> End(["结束"])
```

**图表来源**
- [src/message.rs:306-318](file://src/message.rs#L306-L318)
- [src/message.rs:672-779](file://src/message.rs#L672-L779)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)

**章节来源**
- [src/message.rs:17-129](file://src/message.rs#L17-L129)
- [src/message.rs:306-318](file://src/message.rs#L306-L318)
- [src/message.rs:422-500](file://src/message.rs#L422-L500)
- [src/message.rs:672-779](file://src/message.rs#L672-L779)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)

### 数据结构定义（消息与值）
- 消息类型
  - CONNECTION_REQUEST, CONNECTION_RESPONSE, PREPARE_REQUEST, PREPARE_RESPONSE, FETCH_REQUEST, FETCH_RESPONSE, APPEND_REQUEST, SUCCESS_RESPONSE, DISCONNECT_MESSAGE, ERROR_RESPONSE
- 值类型
  - Null, Boolean, Int8/16/32/64, UInt8/16/32/64, Float32/64, Varchar, Blob, Hugeint
- 结果集分批
  - 每批 DataChunk 包含多行、多列，列内为向量存储
  - 服务端默认每批最多若干 DataChunk，超出部分后续通过 FETCH_REQUEST 拉取

**章节来源**
- [src/message.rs:19-68](file://src/message.rs#L19-L68)
- [src/message.rs:133-151](file://src/message.rs#L133-L151)
- [src/message.rs:163-176](file://src/message.rs#L163-L176)
- [src/server.rs:210-210](file://src/server.rs#L210-L210)

### 使用示例

#### curl 示例
- 启动服务器（示例）
  - 通过 DuckDB 表函数启动本地服务器，获取 listen_url 与 token
- 发送 /quack 请求
  - 将 QuackMessage（二进制）发送至 listen_url/quack
  - Content-Type: application/vnd.duckdb
  - 注意：需要先发起 CONNECTION_REQUEST 获取 connection_id，再进行 PREPARE_REQUEST/FETCH_REQUEST/APPEND_REQUEST/DISCONNECT

**章节来源**
- [test/sql/quack.test:11-21](file://test/sql/quack.test#L11-L21)
- [src/server.rs:803-815](file://src/server.rs#L803-L815)

#### HTTP 客户端实现要点
- 二进制编解码
  - 使用协议层提供的编码/解码函数
- 连接生命周期
  - 先发送 CONNECTION_REQUEST（携带 auth_string/token），获得 connection_id
  - 发送 PREPARE_REQUEST(sql)，根据 needs_more_fetch 决定是否继续 FETCH_REQUEST
  - 如需插入数据，发送 APPEND_REQUEST
  - 完成后发送 DISCONNECT
- 错误处理
  - 捕获 HTTP 层错误（4xx/5xx）
  - 解析协议层 ErrorResponse 并提示用户

**章节来源**
- [src/message.rs:672-779](file://src/message.rs#L672-L779)
- [src/server.rs:212-369](file://src/server.rs#L212-L369)

#### Spring Boot 接入示例
- 控制器
  - /quack，POST，consumes=application/vnd.duckdb，produces=application/vnd.duckdb
- 模型
  - QuackMessage.java 定义了各消息类型的 Java 对应类
- 说明
  - 该示例展示了如何以 HTTP 接入 Quack 协议，便于现有 Java 生态系统集成

**章节来源**
- [spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java:14-33](file://spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java#L14-L33)
- [spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java:20-162](file://spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java#L20-L162)

## 依赖分析
- Rust 依赖
  - axum/tokio/tower：HTTP 服务器与运行时
  - dashmap：并发连接映射
  - uuid：会话 ID 生成
  - bytes：字节流处理
- Java 依赖（Spring Boot 示例）
  - Spring MVC：REST 控制器
  - Jackson（隐含）：JSON 序列化（示例中未直接使用）

```mermaid
graph LR
Cargo["Cargo.toml 依赖"] --> Rust["Rust 服务器"]
Cargo --> Axum["axum"]
Cargo --> Tokio["tokio"]
Cargo --> Dashmap["dashmap"]
Cargo --> UUID["uuid"]
Cargo --> Bytes["bytes"]
Java["Spring Boot 示例"] --> Ctrl["QuackProtocolController"]
Java --> Model["QuackMessage 模型"]
```

**图表来源**
- [Cargo.toml:14-32](file://Cargo.toml#L14-L32)
- [spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java:1-34](file://spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java#L1-L34)
- [spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java:1-60](file://spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java#L1-L60)

**章节来源**
- [Cargo.toml:14-32](file://Cargo.toml#L14-L32)
- [spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java:1-34](file://spring-boot-server/src/main/java/com/quack/server/quack/QuackProtocolController.java#L1-L34)
- [spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java:1-60](file://spring-boot-server/src/main/java/com/quack/server/quack/protocol/QuackMessage.java#L1-L60)

## 性能考虑
- 传输优化
  - 二进制消息紧凑，减少序列化开销
  - DataChunk 批量传输，降低网络往返次数
- 服务端优化
  - 单连接专用线程 + C API 执行，避免 rs RefCell 线程限制
  - 连接池复用 duckdb_connection，避免频繁创建销毁
  - 分批返回结果（MAX_CHUNKS_PER_BATCH），控制内存占用
- 客户端优化
  - 合理设置 HTTP 客户端超时与重试
  - 避免短连接风暴，尽量复用连接
  - 对大结果集采用流式拉取（FETCH_REQUEST）

**章节来源**
- [src/server.rs:210-210](file://src/server.rs#L210-L210)
- [src/server.rs:58-84](file://src/server.rs#L58-L84)
- [src/server.rs:378-458](file://src/server.rs#L378-L458)

## 故障排查指南
- 无法连接
  - 检查 URI 是否正确（quack:主机:端口），默认端口 9494
  - 确认 token 是否匹配（服务端对 auth_string 进行恒时比较）
- 版本不兼容
  - 服务端仅支持 Quack 协议版本 1；客户端需满足 min/max supported version
- 查询失败
  - 检查 SQL 语法与权限
  - 查看 ErrorResponse 的 message 字段
- 性能问题
  - 调整 DataChunk 大小与批次数
  - 使用连接池与长连接
- CORS 问题
  - 确认 OPTIONS 预检已正确返回允许的来源/方法/头

**章节来源**
- [src/uri.rs:17-125](file://src/uri.rs#L17-L125)
- [src/server.rs:244-248](file://src/server.rs#L244-L248)
- [src/server.rs:213-224](file://src/server.rs#L213-L224)
- [src/server.rs:792-801](file://src/server.rs#L792-L801)

## 结论
POST /quack 提供了基于二进制消息协议的高效远程查询与数据插入能力。通过严格的认证、版本检查与分批传输，既保证了安全性也兼顾了性能。结合 Rust 的 axum 服务器与 Java 的 Spring Boot 示例，可快速在不同技术栈中集成。

## 附录

### API 规范摘要
- 端点：POST /quack
- 请求头：
  - Content-Type: application/vnd.duckdb
- 请求体：QuackMessage（二进制）
- 响应头：
  - Content-Type: application/vnd.duckdb
  - Access-Control-Allow-Origin: *
- 响应体：QuackMessage（二进制）
- 状态码：200/404/405/415/500

**章节来源**
- [src/server.rs:792-801](file://src/server.rs#L792-L801)
- [src/server.rs:803-815](file://src/server.rs#L803-L815)