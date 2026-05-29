# FFI 互操作实现

<cite>
**本文引用的文件**
- [cpp/src/quack_ffi.hpp](file://cpp/src/quack_ffi.hpp)
- [src/ffi.rs](file://src/ffi.rs)
- [cpp/src/quack_register.cpp](file://cpp/src/quack_register.cpp)
- [cpp/src/quack_storage_extension.cpp](file://cpp/src/quack_storage_extension.cpp)
- [src/lib.rs](file://src/lib.rs)
- [src/client.rs](file://src/client.rs)
- [src/message.rs](file://src/message.rs)
- [src/scan.rs](file://src/scan.rs)
- [cpp/src/quack_catalog.cpp](file://cpp/src/quack_catalog.cpp)
- [cpp/src/quack_transaction_manager.cpp](file://cpp/src/quack_transaction_manager.cpp)
- [Cargo.toml](file://Cargo.toml)
- [cpp/include/duckdb.h](file://cpp/include/duckdb.h)
</cite>

## 目录
1. [引言](#引言)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考量](#性能考量)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录](#附录)

## 引言
本文件面向 MySQL Quack 的 Rust 与 C++ FFI 互操作实现，系统性阐述接口设计原则、数据类型映射、内存管理策略；深入分析 Rust 到 C++ 的函数调用机制、错误处理传递与生命周期管理；解释 C++ 到 Rust 的回调机制、闭包封装与异步调用处理；并给出内存安全保证、指针验证与缓冲区边界检查等实践建议。文档同时提供使用示例、性能影响分析、调试技巧以及常见陷阱与解决方案。

## 项目结构
该项目采用“Rust 扩展库 + C++ DuckDB StorageExtension”的混合架构：
- Rust 侧提供动态库（cdylib/staticlib），暴露 FFI 接口给 C++ 调用，并实现 HTTP 客户端、消息编解码与扫描函数。
- C++ 侧通过 DuckDB 的 StorageExtension 机制注册扩展，调用 Rust 暴露的 FFI 接口以完成远端元数据与数据扫描。

```mermaid
graph TB
subgraph "Rust 侧"
RLib["Rust 动态库<br/>cdylib/staticlib"]
RFFI["Rust FFI 接口<br/>ffi.rs"]
RClient["HTTP 客户端<br/>client.rs"]
RMsg["消息编解码<br/>message.rs"]
RVTab["表函数实现<br/>scan.rs"]
end
subgraph "C++ 侧"
CExt["StorageExtension<br/>quack_storage_extension.cpp"]
CCfg["DBConfig 注册<br/>quack_register.cpp"]
CCat["Catalog 实现<br/>quack_catalog.cpp"]
CTxn["事务管理器<br/>quack_transaction_manager.cpp"]
CDuck["DuckDB 头文件<br/>duckdb.h"]
end
RLib --> RFFI
RFFI --> RClient
RFFI --> RMsg
RLib --> RVTab
CExt --> RFFI
CCfg --> CExt
CCat --> RFFI
CTxn --> CExt
CExt --> CDuck
```

**图表来源**
- [src/ffi.rs:1-536](file://src/ffi.rs#L1-L536)
- [cpp/src/quack_ffi.hpp:1-76](file://cpp/src/quack_ffi.hpp#L1-L76)
- [cpp/src/quack_register.cpp:1-29](file://cpp/src/quack_register.cpp#L1-L29)
- [cpp/src/quack_storage_extension.cpp:1-44](file://cpp/src/quack_storage_extension.cpp#L1-L44)
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)
- [src/client.rs:1-151](file://src/client.rs#L1-L151)
- [src/message.rs:1-800](file://src/message.rs#L1-L800)
- [src/scan.rs:1-317](file://src/scan.rs#L1-L317)
- [cpp/src/quack_catalog.cpp:1-165](file://cpp/src/quack_catalog.cpp#L1-L165)
- [cpp/src/quack_transaction_manager.cpp:1-37](file://cpp/src/quack_transaction_manager.cpp#L1-L37)
- [cpp/include/duckdb.h:1-800](file://cpp/include/duckdb.h#L1-L800)

**章节来源**
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)

## 核心组件
- Rust FFI 接口（quack_ffi_*）：提供 Catalog 与 Scan 两类能力，返回 C 风格指针与字符串，供 C++ 直接调用。
- C++ StorageExtension：通过 FFI 注册到 DuckDB，负责 ATTACH 流程中的 Catalog 读取与表项构建。
- HTTP 客户端与消息编解码：Rust 侧实现二进制协议编解码，支持 PREPARE/FETCH 等消息。
- 表函数实现：quack_query 等，将远端查询结果以 DataChunk 形式写入 DuckDB 输出向量。
- DBConfig 注册桥接：Rust 通过 FFI 将 StorageExtension 注册到 DuckDB。

**章节来源**
- [cpp/src/quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [src/ffi.rs:61-536](file://src/ffi.rs#L61-L536)
- [cpp/src/quack_register.cpp:15-28](file://cpp/src/quack_register.cpp#L15-L28)
- [src/client.rs:1-151](file://src/client.rs#L1-L151)
- [src/message.rs:1-800](file://src/message.rs#L1-L800)
- [src/scan.rs:80-240](file://src/scan.rs#L80-L240)

## 架构总览
下图展示从 DuckDB 到远端服务器的完整调用链路，包括 ATTACH、Catalog 读取、Scan 预处理与分批拉取。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB"
participant Ext as "StorageExtension"
participant Rust as "Rust FFI"
participant Srv as "远端 Quack 服务器"
DuckDB->>Ext : "ATTACH 'quack : ...' AS alias"
Ext->>Rust : "quack_ffi_get_catalog(uri)"
Rust->>Srv : "HTTP 连接/认证"
Srv-->>Rust : "Catalog 元数据"
Rust-->>Ext : "QuackFFICatalog*"
Ext->>Ext : "构建 Schema/Table/Column"
Ext-->>DuckDB : "可用的 Catalog"
DuckDB->>Rust : "quack_ffi_scan_start(uri, sql)"
Rust->>Srv : "PREPARE"
Srv-->>Rust : "PrepareResponse(列名/类型/初始批次)"
Rust-->>DuckDB : "QuackScanResult*"
loop 分批拉取
DuckDB->>Rust : "quack_ffi_scan_fetch(result, max_rows)"
Rust->>Srv : "FETCH(uuid)"
Srv-->>Rust : "FetchResponse(若干 DataChunk)"
Rust-->>DuckDB : "行值数组(字符串指针)"
end
```

**图表来源**
- [cpp/src/quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)
- [src/ffi.rs:297-366](file://src/ffi.rs#L297-L366)
- [src/ffi.rs:433-524](file://src/ffi.rs#L433-L524)
- [src/client.rs:22-58](file://src/client.rs#L22-L58)
- [src/message.rs:208-250](file://src/message.rs#L208-L250)

## 详细组件分析

### Rust FFI 接口设计与数据类型映射
- 指针与句柄
  - Catalog 句柄：QuackFFICatalog 作为 opaque 指针，由 Rust Box 化后返回，C++ 仅通过 FFI 函数访问。
  - Scan 结果句柄：QuackScanResult 同样为 opaque 指针，内部持有列名、列类型、待取数据队列、连接与 UUID 等。
- 字符串与所有权
  - 所有对外返回的字符串均来自 CString，C++ 仅获得只读指针，且生命周期由 Rust 侧保持。
  - Scan 的字符串值通过 out_values 数组返回，C++ 必须在下次调用前或释放前使用完毕。
- 类型映射
  - C++ int32_t ↔ Rust i32
  - C++ const char* ↔ Rust *const c_char（UTF-8）
  - C++ void* → Rust *mut c_void（DBConfig 指针）
- 错误处理
  - 失败路径统一返回空指针或 0 计数，调用方需显式检查空指针与计数。

```mermaid
classDiagram
class QuackFFICatalog {
+schemas : Vec<FFISchemaInfo>
}
class FFISchemaInfo {
+name : CString
+tables : Vec<FFITableInfo>
}
class FFITableInfo {
+name : CString
+columns : Vec<FFIColumnInfo>
}
class FFIColumnInfo {
+name : CString
+type_name : CString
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
QuackFFICatalog --> FFISchemaInfo
FFISchemaInfo --> FFITableInfo
FFITableInfo --> FFIColumnInfo
```

**图表来源**
- [src/ffi.rs:18-57](file://src/ffi.rs#L18-L57)

**章节来源**
- [cpp/src/quack_ffi.hpp:11-75](file://cpp/src/quack_ffi.hpp#L11-L75)
- [src/ffi.rs:18-57](file://src/ffi.rs#L18-L57)

### Rust 到 C++ 的函数调用机制与生命周期
- 注册 StorageExtension
  - Rust 通过 quack_cpp_register_storage_ext(db_ptr, ext_name) 调用 C++，将 QuackStorageExtension 注册到 DuckDB 的 DBConfig。
  - db_ptr 是 DuckDB*，Rust 以 c_void* 接收并转回 C++ 指针。
- 生命周期管理
  - Catalog/Scan 句柄由 Rust Box 化并返回，C++ 仅能通过对应释放函数归还所有权。
  - Scan 的字符串存储在 Rust 侧维护，确保在下一次 fetch 或释放前有效。

```mermaid
sequenceDiagram
participant Rust as "Rust"
participant Cpp as "C++"
participant Duck as "DuckDB"
Rust->>Cpp : "quack_cpp_register_storage_ext(db_ptr, ext_name)"
Cpp->>Duck : "StorageExtension : : Register(config, ext_name, extension)"
Duck-->>Cpp : "注册成功"
```

**图表来源**
- [src/lib.rs:374-380](file://src/lib.rs#L374-L380)
- [cpp/src/quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)

**章节来源**
- [src/lib.rs:374-380](file://src/lib.rs#L374-L380)
- [cpp/src/quack_register.cpp:15-28](file://cpp/src/quack_register.cpp#L15-L28)

### C++ 到 Rust 的回调与 Catalog/Scan 交互
- ATTACH 流程
  - StorageExtension::attach 调用 quack_ffi_get_catalog，读取远端 Catalog 并构建本地 Catalog。
  - Catalog 构建完成后释放 QuackFFICatalog。
- Scan 流程
  - quack_ffi_scan_start 返回 QuackScanResult，随后循环调用 quack_ffi_scan_fetch 获取行值数组。
  - C++ 仅保存指针，不负责释放；Rust 侧在下一次 fetch 或释放时回收。

```mermaid
sequenceDiagram
participant Ext as "StorageExtension"
participant Rust as "Rust FFI"
participant Srv as "远端服务器"
Ext->>Rust : "quack_ffi_get_catalog(uri)"
Rust->>Srv : "HTTP 连接/认证"
Srv-->>Rust : "Catalog 元数据"
Rust-->>Ext : "QuackFFICatalog*"
Ext->>Ext : "构建本地 Catalog/Schema/Table"
Ext->>Rust : "quack_ffi_free_catalog(ptr)"
Ext->>Rust : "quack_ffi_scan_start(uri, sql)"
Rust->>Srv : "PREPARE"
Srv-->>Rust : "PrepareResponse"
Rust-->>Ext : "QuackScanResult*"
loop 分批拉取
Ext->>Rust : "quack_ffi_scan_fetch(result, max_rows)"
Rust->>Srv : "FETCH(uuid)"
Srv-->>Rust : "FetchResponse"
Rust-->>Ext : "out_values[row*col]"
end
```

**图表来源**
- [cpp/src/quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)
- [cpp/src/quack_catalog.cpp:18-45](file://cpp/src/quack_catalog.cpp#L18-L45)
- [src/ffi.rs:297-366](file://src/ffi.rs#L297-L366)
- [src/ffi.rs:433-524](file://src/ffi.rs#L433-L524)

**章节来源**
- [cpp/src/quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)
- [cpp/src/quack_catalog.cpp:18-45](file://cpp/src/quack_catalog.cpp#L18-L45)
- [src/ffi.rs:297-366](file://src/ffi.rs#L297-L366)
- [src/ffi.rs:433-524](file://src/ffi.rs#L433-L524)

### 内存安全与指针验证
- 指针校验
  - 所有 FFI 入口均对空指针进行检查，失败返回空指针或 0。
- 字符串生命周期
  - 返回的 const char* 指针由 Rust 侧的 CString 保证有效，直到下一次 fetch 或释放。
- 缓冲区边界
  - Scan fetch 要求 C++ 提供足够大的 out_values 缓冲（max_rows * col_count），并按 row*col 线性布局写入。
- 线程安全
  - ScanResult 内部使用 Mutex 保护待取队列；Rust 侧也持有 Arc<QuackClientConnection>，避免跨线程共享未同步状态。

```mermaid
flowchart TD
Start(["进入 quack_ffi_scan_fetch"]) --> CheckPtr["检查 result/out_values 非空"]
CheckPtr --> |为空| RetZero["返回 0"]
CheckPtr --> |非空| LockChunks["锁定 chunks 队列"]
LockChunks --> Empty{"队列为空？"}
Empty --> |是| Needs{"needs_more_fetch？"}
Needs --> |否| RetZero
Needs --> |是| FetchMore["发送 FETCH 请求"]
FetchMore --> RespOK{"响应有效？"}
RespOK --> |否| RetZero
RespOK --> |是| PushQ["加入队列并解锁"]
Empty --> |否| PopOne["弹出一个 DataChunk"]
PopOne --> Convert["转换为 CString 并写入 out_values"]
Convert --> KeepAlive["_string_storage 保留本次字符串"]
KeepAlive --> Unlock["解锁并返回行数"]
```

**图表来源**
- [src/ffi.rs:433-524](file://src/ffi.rs#L433-L524)

**章节来源**
- [src/ffi.rs:433-524](file://src/ffi.rs#L433-L524)

### 错误处理传递
- Rust 侧
  - 大多数错误路径返回空指针或 0，调用方需显式判断。
  - HTTP 请求失败、解码失败、类型不匹配等均以 Result 包裹并在 FFI 层转换为失败指针。
- C++ 侧
  - 对于 quack_ffi_get_catalog 返回空指针，抛出异常提示连接失败。
  - 对于注册失败，记录警告并禁用 ATTACH 语法。

**章节来源**
- [src/ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [cpp/src/quack_storage_extension.cpp:20-26](file://cpp/src/quack_storage_extension.cpp#L20-L26)
- [src/lib.rs:376-380](file://src/lib.rs#L376-L380)

### 使用示例与最佳实践
- ATTACH 远端 Catalog
  - 在 DuckDB 中执行 ATTACH 'quack:hostname:port?token=xxx' AS alias，触发 StorageExtension.attach，读取远端 Catalog 并构建本地 Catalog。
- 直接查询远端数据
  - 使用 quack_query('quack:...', 'SELECT ...')，内部走 PREPARE/FETCH 流程，将结果写入 DuckDB 输出。
- 性能建议
  - 合理设置 max_rows，减少 HTTP 往返次数。
  - 复用 QuackClientConnection，避免频繁建立连接。
  - 使用 Arc 缓存连接，降低锁竞争。

**章节来源**
- [src/scan.rs:84-138](file://src/scan.rs#L84-L138)
- [src/client.rs:61-115](file://src/client.rs#L61-L115)

## 依赖关系分析
- Rust 依赖
  - duckdb 与 libduckdb-sys：提供扩展入口、VTab 接口与 C API。
  - ureq：HTTP 客户端，负责与远端服务器通信。
  - tokio、axum：HTTP 服务器（示例），用于本地开发与测试。
- C++ 依赖
  - duckdb.h：DuckDB C API，提供 DBConfig、StorageExtension、Catalog 等类型与函数。

```mermaid
graph LR
Rust["Rust 扩展库"] --> DuckDBRS["duckdb / libduckdb-sys"]
Rust --> Ureq["ureq"]
Rust --> Tokio["tokio/axum"]
Cpp["C++ 扩展"] --> DuckDBCPP["duckdb.h"]
Cpp --> Rust
```

**图表来源**
- [Cargo.toml:14-32](file://Cargo.toml#L14-L32)
- [cpp/include/duckdb.h:1-800](file://cpp/include/duckdb.h#L1-L800)

**章节来源**
- [Cargo.toml:14-32](file://Cargo.toml#L14-L32)
- [cpp/include/duckdb.h:1-800](file://cpp/include/duckdb.h#L1-L800)

## 性能考量
- 网络开销
  - PREPARE 与后续 FETCH 会产生网络往返，建议批量拉取（增大 max_rows）以减少 RTT。
- 内存占用
  - Scan 结果在 Rust 侧以 VecDeque<DataChunk> 缓存，注意控制并发与队列长度。
- 编解码成本
  - 二进制协议紧凑，但字符串序列化仍有一定开销；尽量减少不必要的列与大对象传输。
- 线程模型
  - Rust 侧使用 Mutex 保护共享状态，避免过度锁竞争；合理利用 Arc 与连接池。

[本节为通用性能讨论，无需具体文件分析]

## 故障排查指南
- ATTACH 失败
  - 检查 URI 格式与 token 是否正确；确认远端服务器可达。
  - 查看 Rust 初始化日志与 C++ 注册返回码。
- 查询无结果或提前结束
  - 确认 needs_more_fetch 标志与 UUID 是否正确传递；检查 FETCH 返回是否为空。
- 字符串异常或崩溃
  - 确保在下一次 fetch 或释放前已复制所需字符串；不要跨调用复用 out_values。
- HTTP 错误
  - 检查 4xx/5xx 状态码与错误消息；确认认证 token 有效。

**章节来源**
- [src/ffi.rs:433-524](file://src/ffi.rs#L433-L524)
- [src/client.rs:22-58](file://src/client.rs#L22-L58)
- [src/lib.rs:376-380](file://src/lib.rs#L376-L380)

## 结论
该实现通过清晰的 FFI 接口与严格的生命周期管理，实现了 Rust 与 C++ 的安全互操作。Rust 负责网络与协议细节，C++ 负责 DuckDB 集成与 Catalog 构建，二者通过 opaque 指针与 CString 字符串协作，既满足 DuckDB 的扩展要求，又保持了良好的内存安全与性能表现。实践中应重视指针校验、缓冲区边界与字符串生命周期，以避免常见陷阱。

## 附录
- 关键 API 概览
  - Catalog：quack_ffi_get_catalog / quack_ffi_free_catalog / quack_ffi_catalog_* 系列
  - Scan：quack_ffi_scan_start / quack_ffi_scan_col_* / quack_ffi_scan_fetch / quack_ffi_scan_free
  - 注册：quack_cpp_register_storage_ext

**章节来源**
- [cpp/src/quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [src/ffi.rs:61-536](file://src/ffi.rs#L61-L536)