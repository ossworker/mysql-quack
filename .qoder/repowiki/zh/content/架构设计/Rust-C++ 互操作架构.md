# Rust-C++ 互操作架构

<cite>
**本文档引用的文件**
- [lib.rs](file://src/lib.rs)
- [ffi.rs](file://src/ffi.rs)
- [quack_ffi.hpp](file://cpp/src/quack_ffi.hpp)
- [quack_register.cpp](file://cpp/src/quack_register.cpp)
- [quack_storage_extension.cpp](file://cpp/src/quack_storage_extension.cpp)
- [quack_storage_extension.hpp](file://cpp/src/quack_storage_extension.hpp)
- [client.rs](file://src/client.rs)
- [message.rs](file://src/message.rs)
- [scan.rs](file://src/scan.rs)
- [attach.rs](file://src/attach.rs)
- [Cargo.toml](file://Cargo.toml)
- [build.rs](file://build.rs)
- [duckdb.h](file://cpp/include/duckdb.h)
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
本文件系统性阐述 MySQL Quack 项目中的 Rust 与 C++ 互操作架构，重点覆盖以下方面：
- FFI 接口设计与内存安全保证
- C API 桥接的设计原理（函数签名映射、数据类型转换、错误处理）
- 静态链接与动态加载两种集成方式的实现细节（符号导出、ABI 兼容性、版本管理）
- 内存管理策略（所有权转移、生命周期管理、资源泄漏防护）
- DuckDB 扩展接口实现（扩展注册、表函数绑定、存储扩展集成）
- 具体代码示例路径、最佳实践与常见陷阱
- 调试技巧与性能优化建议

## 项目结构
该项目采用“Rust 扩展 + C++ 存储扩展”的混合架构：
- Rust 层负责 DuckDB 扩展入口、表函数注册、消息协议编解码、HTTP 客户端与服务器交互。
- C++ 层负责 DuckDB 存储扩展注册、ATTACH 语义的 Catalog/Schema/Table 视图生成、事务管理桥接。
- 二者通过一组稳定的 FFI 函数进行通信，确保跨语言边界的安全与高效。

```mermaid
graph TB
subgraph "Rust 扩展"
RLib["src/lib.rs<br/>扩展入口与表函数"]
RScan["src/scan.rs<br/>quack_query 表函数"]
RAttach["src/attach.rs<br/>quack_attach/detach 表函数"]
RClient["src/client.rs<br/>HTTP 客户端"]
RMsg["src/message.rs<br/>消息协议编解码"]
RFFI["src/ffi.rs<br/>Rust 侧 FFI 桥"]
end
subgraph "C++ 存储扩展"
CReg["cpp/src/quack_register.cpp<br/>注册 StorageExtension"]
CExt["cpp/src/quack_storage_extension.cpp<br/>StorageExtension 实现"]
CExtH["cpp/src/quack_storage_extension.hpp"]
CFFI["cpp/src/quack_ffi.hpp<br/>C++ 侧 FFI 声明"]
end
subgraph "DuckDB"
DAPI["cpp/include/duckdb.h<br/>C API 头文件"]
end
RLib --> RScan
RLib --> RAttach
RLib --> RFFI
RScan --> RClient
RScan --> RMsg
RAttach --> RMsg
RFFI --> CFFI
CReg --> CExt
CExt --> CFFI
CExt --> DAPI
RFFI --> DAPI
```

图表来源
- [lib.rs:315-414](file://src/lib.rs#L315-L414)
- [scan.rs:84-240](file://src/scan.rs#L84-L240)
- [attach.rs:79-196](file://src/attach.rs#L79-L196)
- [client.rs:11-151](file://src/client.rs#L11-L151)
- [message.rs:1-1108](file://src/message.rs#L1-L1108)
- [ffi.rs:1-536](file://src/ffi.rs#L1-L536)
- [quack_register.cpp:15-28](file://cpp/src/quack_register.cpp#L15-L28)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [duckdb.h:1-200](file://cpp/include/duckdb.h#L1-L200)

章节来源
- [lib.rs:1-416](file://src/lib.rs#L1-L416)
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [build.rs:1-32](file://build.rs#L1-L32)

## 核心组件
- 扩展入口与表函数注册：Rust 扩展通过自定义入口初始化 DuckDB 扩展 API，注册多个表函数（如 quack_query、quack_serve、quack_stop、quack_server_list、quack_attach、quack_detach），并注册 C++ StorageExtension。
- 消息协议与 HTTP 通信：Rust 侧实现与 C++ 服务器的二进制消息协议，基于 HTTP 传输，支持连接建立、SQL 预处理、分批拉取数据、断开连接等。
- FFI 桥接：Rust 与 C++ 之间通过一组稳定的 extern "C" 函数交换 Catalog 元数据与扫描结果句柄，确保跨语言边界的数据安全与生命周期管理。
- C++ 存储扩展：实现 DuckDB StorageExtension，支持 ATTACH 'quack:...' AS alias 语法，通过 Rust FFI 获取远端元数据并生成本地视图。

章节来源
- [lib.rs:315-414](file://src/lib.rs#L315-L414)
- [message.rs:1-1108](file://src/message.rs#L1-L1108)
- [ffi.rs:61-536](file://src/ffi.rs#L61-L536)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)

## 架构总览
下图展示 Rust 与 C++ 之间的关键交互流程，包括扩展初始化、表函数调用、存储扩展注册与 ATTACH 语义实现。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 引擎"
participant RustExt as "Rust 扩展(lib.rs)"
participant ScanVT as "quack_query 表函数(scan.rs)"
participant Client as "HTTP 客户端(client.rs)"
participant Msg as "消息协议(message.rs)"
participant CppExt as "C++ StorageExtension"
participant CppReg as "C++ 注册器(register.cpp)"
DuckDB->>RustExt : 调用 quack_init_c_api
RustExt->>RustExt : duckdb_rs_extension_api_init
RustExt->>DuckDB : 获取 duckdb_database 指针
RustExt->>RustExt : 预创建连接池(CONN_POOL)
RustExt->>DuckDB : 注册表函数(quack_query/serve/stop/list/attach/detach)
RustExt->>CppReg : 调用 quack_cpp_register_storage_ext
CppReg->>CppExt : StorageExtension : : Register
DuckDB->>ScanVT : 调用 quack_query 绑定/初始化/执行
ScanVT->>Client : connect_to_server
Client->>Msg : encode_message(PREPARE)
Client->>Server : HTTP POST /quack
Server-->>Client : QUACK_MESSAGE(PREPARE_RESPONSE)
Client-->>ScanVT : DataChunk 列表
loop 分批拉取
DuckDB->>ScanVT : 下一次 func 调用
ScanVT->>Client : encode_message(FETCH)
Client->>Server : HTTP POST /quack
Server-->>Client : QUACK_MESSAGE(FETCH_RESPONSE)
Client-->>ScanVT : DataChunk 列表
end
```

图表来源
- [lib.rs:315-414](file://src/lib.rs#L315-L414)
- [scan.rs:84-240](file://src/scan.rs#L84-L240)
- [client.rs:134-151](file://src/client.rs#L134-L151)
- [message.rs:673-800](file://src/message.rs#L673-L800)
- [quack_register.cpp:15-28](file://cpp/src/quack_register.cpp#L15-L28)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)

## 详细组件分析

### Rust 扩展入口与表函数
- 扩展入口：通过自定义入口函数初始化 DuckDB 扩展 API，预创建连接池以规避跨线程 duckdb_connect 限制；注册多个表函数，包括 quack_query、quack_serve、quack_stop、quack_server_list、quack_attach、quack_detach。
- 全局状态：维护活跃服务器注册表与连接池，提供并发安全访问。
- 错误处理：通过 access.set_error 将 Rust 错误传递给 DuckDB。

章节来源
- [lib.rs:315-414](file://src/lib.rs#L315-L414)

### quack_query 表函数（扫描）
- 绑定阶段：解析 URI、提取 token、连接远端服务器、发送 PREPARE 请求、注册输出列类型。
- 初始化阶段：准备本地缓冲队列与完成标志。
- 执行阶段：优先使用初始批次，随后按需发送 FETCH 请求，将 DataChunk 写入 DuckDB FlatVector。
- 类型映射：将内部 LogicalTypeId 映射为 DuckDB 的 LogicalTypeId。

章节来源
- [scan.rs:84-240](file://src/scan.rs#L84-L240)
- [message.rs:133-176](file://src/message.rs#L133-L176)

### quack_attach / quack_detach（视图桥接）
- quack_attach：解析 URI、连接远端获取 Catalog、构建视图名（处理同名冲突）、通过 C API 执行 DDL 创建 schema 与视图。
- quack_detach：删除 schema（CASCADE）以移除所有视图。
- DDL 执行：从全局连接池借取连接，执行 SQL 后归还。

章节来源
- [attach.rs:79-196](file://src/attach.rs#L79-L196)
- [attach.rs:224-283](file://src/attach.rs#L224-L283)

### HTTP 客户端与消息协议
- HTTP 客户端：基于 ureq，封装连接、请求与响应解析，支持类型化 FETCH。
- 消息协议：定义消息枚举、头部与主体字段，实现二进制序列化/反序列化，兼容 DuckDB BinarySerializer 格式。
- 连接管理：QuackClientConnection 提供连接缓存与断开清理。

章节来源
- [client.rs:11-151](file://src/client.rs#L11-L151)
- [message.rs:1-1108](file://src/message.rs#L1-L1108)

### Rust 与 C++ 的 FFI 桥接
- Catalog FFI：Rust 侧将远端 Catalog 转换为 C 友好的结构，提供计数与名称查询接口；C++ 侧通过 quack_ffi_get_catalog 获取并读取。
- 扫描 FFI：Rust 侧提供 quack_ffi_scan_start/col_count/col_name/col_type/fetch/free，C++ 侧按需调用；fetch 返回字符串指针，生命周期由 Rust 侧保持。
- 存储扩展注册：Rust 通过 quack_cpp_register_storage_ext 调用 C++ 注册器，将 StorageExtension 注册到 DuckDB DBConfig。

章节来源
- [ffi.rs:61-536](file://src/ffi.rs#L61-L536)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [quack_register.cpp:15-28](file://cpp/src/quack_register.cpp#L15-L28)

### C++ 存储扩展实现
- StorageExtension：实现 attach 与 create_transaction_manager，ATTACH 时调用 Rust FFI 获取 Catalog 并构造本地 Catalog。
- 注册流程：C++ 通过 quack_cpp_register_storage_ext 将扩展注册到 DuckDB。

章节来源
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)
- [quack_storage_extension.hpp:12-15](file://cpp/src/quack_storage_extension.hpp#L12-L15)
- [quack_register.cpp:15-28](file://cpp/src/quack_register.cpp#L15-L28)

### 类关系图（代码级）
```mermaid
classDiagram
class QuackFFICatalog {
+schemas : Vec<FFISchemaInfo>
}
class QuackScanResult {
+col_names : Vec<CString>
+col_types : Vec<CString>
+chunks : Mutex<VecDeque<DataChunk>>
+client_conn : Arc<QuackClientConnection>
+needs_more_fetch : bool
+result_uuid : (i64,u64)
+col_logical_types : Vec<LogicalTypeId>
+_string_storage : Vec<CString>
}
class QuackClientConnection {
+uri : QuackUri
+connection_id : String
+cached_clients : Mutex<Vec<QuackClient>>
+max_cached : usize
+request(msg) QuackMessage
+request_with_types(msg, types) QuackMessage
}
class QuackClient {
+uri : QuackUri
+agent : ureq : : Agent
+request(msg) QuackMessage
+request_with_types(msg, types) QuackMessage
}
class QuackMessage {
+msg_type() MessageType
+connection_id() &str
}
class QuackQueryVTab {
+bind()
+init()
+func()
+parameters()
}
QuackFFICatalog <.. QuackScanResult : "Rust 持有"
QuackScanResult --> QuackClientConnection : "使用"
QuackClientConnection --> QuackClient : "缓存"
QuackClient --> QuackMessage : "发送/接收"
QuackQueryVTab --> QuackClientConnection : "绑定阶段创建"
```

图表来源
- [ffi.rs:21-57](file://src/ffi.rs#L21-L57)
- [client.rs:63-151](file://src/client.rs#L63-L151)
- [message.rs:263-274](file://src/message.rs#L263-L274)
- [scan.rs:84-146](file://src/scan.rs#L84-L146)

## 依赖关系分析
- 构建期依赖：Rust 通过 build.rs 使用 cc::Build 编译 C++ 存储扩展源文件，允许未解析符号（动态查找），最终链接到 cdylib。
- 运行期依赖：Rust 依赖 duckdb 与 libduckdb_sys（启用 loadable-extension 特性），C++ 依赖 DuckDB C API 头文件。
- 集成方式：C++ 存储扩展以动态库形式与 DuckDB 运行时链接，Rust 扩展以 cdylib 形式被 DuckDB 加载。

```mermaid
graph LR
Cargo["Cargo.toml<br/>crate-type: cdylib/staticlib"] --> BuildRS["build.rs<br/>cc::Build 编译 C++"]
BuildRS --> LibCpp["libquack_cpp.a/.so"]
LibCpp --> DuckDBRuntime["DuckDB 运行时"]
RustCDY["Rust cdylib"] --> DuckDBRuntime
DuckDBRuntime --> RustCDY
DuckDBRuntime --> LibCpp
```

图表来源
- [Cargo.toml:6-8](file://Cargo.toml#L6-L8)
- [build.rs:5-31](file://build.rs#L5-L31)

章节来源
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [build.rs:1-32](file://build.rs#L1-L32)

## 性能考量
- 连接池：在扩展初始化阶段预创建连接池，避免跨线程 duckdb_connect 限制，减少后续表函数调用的连接开销。
- 批量传输：消息协议支持 DataChunk 列表，配合 FETCH 分批拉取，降低单次 HTTP 请求负载。
- 字符串管理：扫描 FFI 中通过 CString 列表在 Rust 侧持有字符串，避免频繁分配与拷贝；注意控制批量大小以平衡内存占用。
- 类型映射：在 quack_query 中将内部 LogicalTypeId 映射为 DuckDB 类型，减少类型转换成本。
- 并发安全：全局服务器注册表与连接池使用 Mutex 保护，注意锁粒度与热点区域。

章节来源
- [lib.rs:44-45](file://src/lib.rs#L44-L45)
- [lib.rs:338-349](file://src/lib.rs#L338-L349)
- [message.rs:488-500](file://src/message.rs#L488-L500)
- [scan.rs:25-48](file://src/scan.rs#L25-L48)

## 故障排查指南
- 扩展初始化失败：检查 quack_init_c_api 的错误回传逻辑，确认 access.set_error 是否被调用；查看返回值与错误字符串。
- ATTACH 失败：确认 URI 包含 token，且 C++ StorageExtension 已成功注册；检查 Rust FFI quack_ffi_get_catalog 返回值。
- quack_query 报错：检查 PREPARE/FETCH 请求是否成功，确认消息协议字段与类型映射正确；关注 DataChunk 列数与行数一致性。
- 连接池耗尽：确保 DDL 执行后连接已归还；检查 execute_ddl 的连接借用与销毁逻辑。
- 内存泄漏：确认 Rust 侧对 QuackFFICatalog/QuackScanResult 的释放调用（quack_ffi_free_catalog/quack_ffi_scan_free）；C++ 侧对 Rust 返回的字符串指针生命周期管理。

章节来源
- [lib.rs:385-414](file://src/lib.rs#L385-L414)
- [quack_storage_extension.cpp:20-30](file://cpp/src/quack_storage_extension.cpp#L20-L30)
- [ffi.rs:132-136](file://src/ffi.rs#L132-L136)
- [ffi.rs:520-524](file://src/ffi.rs#L520-L524)
- [attach.rs:26-60](file://src/attach.rs#L26-L60)

## 结论
MySQL Quack 通过精心设计的 FFI 桥接与表函数/存储扩展机制，实现了 Rust 与 C++ 的深度互操作。该架构在保证内存安全的前提下，提供了灵活的远端查询能力与 ATTACH 语义，具备良好的可扩展性与运行时稳定性。通过合理的连接池、批量传输与类型映射策略，能够在性能与可靠性之间取得良好平衡。

## 附录

### FFI 函数签名与数据类型映射
- Catalog FFI：Rust 暴露 quack_ffi_get_catalog/quack_ffi_free_catalog 等，C++ 通过 quack_ffi_catalog_* 系列函数读取 schema/table/column 信息。
- 扫描 FFI：Rust 暴露 quack_ffi_scan_start/col_count/col_name/col_type/fetch/free；C++ 通过 quack_ffi_scan_* 调用，fetch 返回字符串数组。
- 存储扩展注册：Rust 调用 quack_cpp_register_storage_ext，C++ 通过 StorageExtension::Register 完成注册。

章节来源
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [ffi.rs:61-536](file://src/ffi.rs#L61-L536)
- [quack_register.cpp:15-28](file://cpp/src/quack_register.cpp#L15-L28)

### 集成方式与 ABI 兼容性
- 动态加载：C++ 存储扩展以动态库形式与 DuckDB 运行时链接，允许未解析符号（-undefined,dynamic_lookup），在运行时解析 DuckDB 内部符号。
- 静态链接：Rust 扩展以 cdylib 形式被 DuckDB 加载；Cargo.toml 指定 crate-type 为 ["cdylib","staticlib"]。
- ABI 兼容：遵循 DuckDB C API 头文件规范，确保类型与枚举编号稳定。

章节来源
- [build.rs:16-31](file://build.rs#L16-L31)
- [Cargo.toml:6-8](file://Cargo.toml#L6-L8)
- [duckdb.h:56-145](file://cpp/include/duckdb.h#L56-L145)

### 最佳实践与常见陷阱
- 最佳实践
  - 在扩展入口阶段预创建连接池，避免跨线程 duckdb_connect 限制。
  - 使用 DataChunk 批量传输与 FETCH 分页，控制内存占用。
  - 严格管理字符串生命周期，确保 C++ 侧不会持有 Rust 侧的悬空指针。
  - 通过 access.set_error 将 Rust 错误清晰地传递给 DuckDB。
- 常见陷阱
  - 忘记释放 Rust 侧的 Catalog/ScanResult，导致内存泄漏。
  - C++ 侧对 fetch 返回的字符串指针生命周期管理不当。
  - URI 中缺少 token 导致 quack_query/attach 失败。
  - C API 执行 DDL 时未归还连接，造成连接池耗尽。

章节来源
- [lib.rs:338-349](file://src/lib.rs#L338-L349)
- [ffi.rs:520-524](file://src/ffi.rs#L520-L524)
- [scan.rs:104-107](file://src/scan.rs#L104-L107)
- [attach.rs:136-148](file://src/attach.rs#L136-L148)