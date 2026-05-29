# FFI 接口设计原则

<cite>
**本文档引用的文件**
- [quack_ffi.hpp](file://cpp/src/quack_ffi.hpp)
- [quack_register.cpp](file://cpp/src/quack_register.cpp)
- [ffi.rs](file://src/ffi.rs)
- [lib.rs](file://src/lib.rs)
- [quack_storage_extension.hpp](file://cpp/src/quack_storage_extension.hpp)
- [message.rs](file://src/message.rs)
- [duckdb.h](file://cpp/include/duckdb.h)
- [extension.hpp](file://cpp/include/duckdb/main/extension.hpp)
- [extension_api.hpp](file://cpp/include/duckdb/main/capi/extension_api.hpp)
- [Cargo.toml](file://Cargo.toml)
- [build.rs](file://build.rs)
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
本文件系统化阐述 MySQL Quack 在 DuckDB 生态中的 FFI 接口设计原则，重点覆盖：
- C++ 到 Rust 的接口设计策略（含 opaque handles 使用、函数命名约定、参数传递规则）
- 避免 DuckDB 命名空间冲突的全局命名空间策略
- 接口的向后兼容性保证、版本管理策略与可扩展性考虑
- 具体接口设计示例、最佳实践指南
- 与 DuckDB 扩展接口的对比分析

## 项目结构
MySQL Quack 将 DuckDB 扩展能力分为三层：
- Rust 层：提供表函数入口、HTTP 服务、消息协议与 FFI 暴露
- C++ 层：实现 DuckDB StorageExtension，并通过 FFI 与 Rust 交互
- DuckDB C API 层：作为运行时宿主，加载扩展并提供版本与兼容性保障

```mermaid
graph TB
subgraph "Rust 层"
RS_LIB["lib.rs<br/>扩展入口与表函数注册"]
RS_FFI["ffi.rs<br/>Rust FFI 实现"]
RS_MSG["message.rs<br/>消息协议"]
end
subgraph "C++ 层"
CPP_HDR["quack_ffi.hpp<br/>FFI 声明"]
CPP_REG["quack_register.cpp<br/>StorageExtension 注册"]
CPP_EXT["quack_storage_extension.hpp<br/>StorageExtension 壳"]
end
subgraph "DuckDB 运行时"
DUCKDB_H["duckdb.h<br/>C API 头文件"]
EXT_API["extension_api.hpp<br/>扩展 API 版本"]
EXT_META["extension.hpp<br/>扩展元数据"]
end
RS_LIB --> RS_FFI
RS_LIB --> RS_MSG
RS_FFI --> CPP_HDR
CPP_REG --> CPP_EXT
CPP_HDR --> DUCKDB_H
RS_LIB --> DUCKDB_H
DUCKDB_H --> EXT_API
DUCKDB_H --> EXT_META
```

图表来源
- [lib.rs:314-383](file://src/lib.rs#L314-L383)
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [quack_storage_extension.hpp:12-15](file://cpp/src/quack_storage_extension.hpp#L12-L15)
- [duckdb.h:1-50](file://cpp/include/duckdb.h#L1-L50)
- [extension_api.hpp:1236-1239](file://cpp/include/duckdb/main/capi/extension_api.hpp#L1236-L1239)
- [extension.hpp:51-79](file://cpp/include/duckdb/main/extension.hpp#L51-L79)

章节来源
- [lib.rs:314-383](file://src/lib.rs#L314-L383)
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [quack_storage_extension.hpp:12-15](file://cpp/src/quack_storage_extension.hpp#L12-L15)
- [duckdb.h:1-50](file://cpp/include/duckdb.h#L1-L50)
- [extension_api.hpp:1236-1239](file://cpp/include/duckdb/main/capi/extension_api.hpp#L1236-L1239)
- [extension.hpp:51-79](file://cpp/include/duckdb/main/extension.hpp#L51-L79)

## 核心组件
- Rust FFI 桥接模块：负责将 Rust 内部类型转换为 C 友好类型，暴露 opaque handles 给 C++ 调用
- C++ FFI 声明与注册：定义全局命名空间下的 FFI 函数，避免与 DuckDB 命名空间冲突；提供 StorageExtension 注册入口
- DuckDB 扩展入口：在 Rust 中初始化扩展 API、注册表函数，并调用 C++ 注册函数以启用 ATTACH 语法
- 消息协议层：定义与 C++ 端兼容的二进制消息格式，确保跨语言通信一致性

章节来源
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [lib.rs:314-383](file://src/lib.rs#L314-L383)
- [message.rs:1-68](file://src/message.rs#L1-L68)

## 架构总览
下图展示从 DuckDB 加载扩展到 C++ 调用 Rust FFI 的完整流程，以及 opaque handles 的所有权与生命周期管理。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 运行时"
participant Rust as "Rust 扩展入口(lib.rs)"
participant CppReg as "C++ 注册(quack_register.cpp)"
participant CppFfi as "C++ FFI 声明(quack_ffi.hpp)"
participant RustFfi as "Rust FFI(ffi.rs)"
DuckDB->>Rust : 调用扩展入口 quack_init_c_api
Rust->>Rust : 初始化扩展 API 与连接池
Rust->>Rust : 注册表函数(如 quack_query/quack_serve)
Rust->>CppReg : 调用 quack_cpp_register_storage_ext(db_ptr, ext_name)
CppReg->>CppFfi : 调用 StorageExtension : : Register(config, "quack", ...)
Note over CppReg,CppFfi : 通过全局命名空间避免命名冲突
Rust->>RustFfi : 暴露 opaque handles 给 C++ 调用
RustFfi-->>DuckDB : 返回 QuackFFICatalog/QuackScanResult 指针
```

图表来源
- [lib.rs:374-380](file://src/lib.rs#L374-L380)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [quack_ffi.hpp:72-75](file://cpp/src/quack_ffi.hpp#L72-L75)
- [ffi.rs:125-129](file://src/ffi.rs#L125-L129)

## 详细组件分析

### 1) Opaque Handles 设计与生命周期
- Rust 侧 opaque handles
  - Catalog：通过 Box 包装，内部持有 CString 列表，返回裸指针给 C++，由 C++ 调用释放函数归还所有权
  - Scan 结果：同样以 Box 包装，内部维护字符串存储与客户端连接，供多次增量拉取
- C++ 侧 opaque handles
  - 仅声明不定义，作为 opaque 指针在 C++ 代码中传递，避免访问内部结构
- 生命周期管理
  - Rust 通过 #[no_mangle] extern "C" 函数显式暴露释放接口，C++ 必须成对调用释放函数
  - Scan 结果在每次 fetch 后保持字符串存储，直到下次 fetch 或释放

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
QuackFFICatalog --> FFISchemaInfo : "包含"
FFISchemaInfo --> FFITableInfo : "包含"
FFITableInfo --> FFIColumnInfo : "包含"
```

图表来源
- [ffi.rs:21-57](file://src/ffi.rs#L21-L57)

章节来源
- [ffi.rs:21-57](file://src/ffi.rs#L21-L57)
- [quack_ffi.hpp:11-15](file://cpp/src/quack_ffi.hpp#L11-L15)

### 2) 函数命名约定与参数传递规则
- 命名约定
  - 前缀统一：quack_ffi_*（Rust 暴露给 C++）、quack_cpp_*（C++ 暴露给 Rust）
  - 功能分组：目录/表/列信息与扫描结果两类接口清晰分离
- 参数传递
  - 字符串：统一使用 const char*，以 C 字符串形式传递；返回的字符串指针由调用方持有，但需遵循所有权约定
  - 数组输出：扫描接口通过 out_values 指针数组输出行数据，调用方负责分配内存
  - 错误处理：返回空指针或 0 表示失败；成功路径返回有效句柄或非零计数
  - 异步/增量：扫描采用分块 fetch，needs_more_fetch 控制是否继续拉取

章节来源
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [ffi.rs:298-366](file://src/ffi.rs#L298-L366)
- [ffi.rs:433-517](file://src/ffi.rs#L433-L517)

### 3) 全局命名空间策略与命名冲突避免
- 设计要点
  - 所有 opaque handles 与 FFI 函数均置于全局命名空间，避免与 duckdb:: 命名空间冲突
  - C++ 注册函数明确接收 db_ptr 与 ext_name，通过 DuckDB 提供的 StorageExtension::Register 完成注册
- 优势
  - 降低符号解析复杂度，避免链接期命名冲突
  - 便于与 DuckDB C API 交互，无需额外命名空间包装

章节来源
- [quack_ffi.hpp:5-6](file://cpp/src/quack_ffi.hpp#L5-L6)
- [quack_ffi.hpp:72-75](file://cpp/src/quack_ffi.hpp#L72-L75)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)

### 4) 向后兼容性与版本管理
- DuckDB 扩展 API 版本
  - 明确的扩展 API 版本号与字符串标识，用于运行时校验
- 扩展元数据
  - 包含 duckdb_version、duckdb_capi_version、extension_version 等字段，用于版本匹配与降级处理
- Rust 扩展版本
  - Cargo.toml 中声明扩展版本，配合 DuckDB 版本锁定，确保 ABI 稳定
- 兼容性策略
  - 新增字段时保留旧字段位置不变，避免破坏现有调用方
  - 通过条件检查与错误回退，兼容不同版本的 DuckDB 运行时

章节来源
- [extension_api.hpp:1236-1239](file://cpp/include/duckdb/main/capi/extension_api.hpp#L1236-L1239)
- [extension.hpp:51-79](file://cpp/include/duckdb/main/extension.hpp#L51-L79)
- [Cargo.toml:1-10](file://Cargo.toml#L1-L10)

### 5) 与 DuckDB 扩展接口的对比分析
- DuckDB C API 扩展接口
  - 通过 duckdb.h 暴露统一的 C API，支持版本宏与可见性控制
  - 扩展入口通过 duckdb_extension_info 与 duckdb_extension_access 交互，提供稳定的 ABI
- Quack 扩展接口
  - 在 DuckDB C API 基础上，增加自定义消息协议与 StorageExtension 注册
  - FFI 层采用全局命名空间，减少命名冲突风险
  - 通过 opaque handles 与显式释放函数，确保跨语言内存安全

章节来源
- [duckdb.h:1-50](file://cpp/include/duckdb.h#L1-L50)
- [lib.rs:314-383](file://src/lib.rs#L314-L383)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)

### 6) 接口设计示例与最佳实践
- 示例：获取目录元数据
  - Rust：quack_ffi_get_catalog 解析 URI，建立连接，抓取目录信息，转换为 FFI 结构并返回 opaque handle
  - C++：通过 quack_ffi_catalog_* 系列函数按索引读取 schema/table/column 名称与类型
- 示例：扫描数据
  - Rust：quack_ffi_scan_start 发送 PREPARE 请求，返回 QuackScanResult；quack_ffi_scan_fetch 分块拉取数据
  - C++：按需调用 fetch，将字符串写入 out_values 指针数组
- 最佳实践
  - 明确所有权：Rust 暴露释放函数，C++ 必须成对调用
  - 输入校验：对空指针与越界索引进行严格检查，返回安全默认值
  - 字符串处理：统一使用 C 字符串，注意空值与静态字符串的区别
  - 错误传播：在 Rust 侧捕获异常并转换为失败状态，C++ 侧据此判断

章节来源
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [quack_ffi.hpp:19-75](file://cpp/src/quack_ffi.hpp#L19-L75)
- [ffi.rs:298-366](file://src/ffi.rs#L298-L366)
- [ffi.rs:433-517](file://src/ffi.rs#L433-L517)

## 依赖关系分析

```mermaid
graph LR
Cargo["Cargo.toml<br/>版本与依赖"]
Build["build.rs<br/>C++ 编译配置"]
DuckH["duckdb.h"]
ExtApi["extension_api.hpp"]
ExtMeta["extension.hpp"]
Cargo --> DuckH
Cargo --> ExtApi
Cargo --> ExtMeta
Build --> DuckH
Build --> ExtMeta
```

图表来源
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [build.rs:1-31](file://build.rs#L1-L31)
- [duckdb.h:1-50](file://cpp/include/duckdb.h#L1-L50)
- [extension_api.hpp:1236-1239](file://cpp/include/duckdb/main/capi/extension_api.hpp#L1236-L1239)
- [extension.hpp:51-79](file://cpp/include/duckdb/main/extension.hpp#L51-L79)

章节来源
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [build.rs:1-31](file://build.rs#L1-L31)

## 性能考量
- 内存管理
  - 使用 Box 包装 opaque handles，避免频繁分配与拷贝
  - Scan 结果的字符串存储在 Rust 侧复用，减少 C++ 与 Rust 之间的字符串分配开销
- I/O 与网络
  - 消息协议采用二进制格式，减少序列化/反序列化成本
  - 分块拉取（chunked fetch）降低单次请求的数据量，提升吞吐
- 并发与锁
  - Scan 结果使用 Mutex 保护队列，避免并发访问问题
- 编译与链接
  - C++ 侧允许未解析符号，由 DuckDB 运行时动态解析，减少编译期耦合

## 故障排查指南
- 常见问题
  - 空指针与越界：检查输入参数与索引范围，确保在 Rust 与 C++ 两侧都进行边界检查
  - 字符串所有权：确认返回的字符串指针由 Rust 保持有效，直至下次 fetch 或释放
  - 版本不匹配：核对 DuckDB 版本与扩展版本，确保扩展 API 版本满足运行时要求
  - 注册失败：检查 C++ 注册函数返回码，确认 db_ptr 与 ext_name 有效
- 排查步骤
  - 启用日志与错误回调，定位失败阶段
  - 使用最小可复现样例，逐步缩小问题范围
  - 对比不同 DuckDB 版本的行为差异

章节来源
- [lib.rs:374-380](file://src/lib.rs#L374-L380)
- [ffi.rs:131-136](file://src/ffi.rs#L131-L136)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)

## 结论
MySQL Quack 的 FFI 接口设计以“全局命名空间 + opaque handles + 显式释放 + 分块拉取”为核心，既避免了与 DuckDB 命名空间冲突，又确保了跨语言内存安全与性能稳定。通过明确的版本管理与兼容性策略，接口具备良好的可扩展性与长期演进能力。建议在后续迭代中持续完善错误处理与日志记录，进一步提升可观测性与可维护性。

## 附录
- 关键接口一览
  - 目录元数据：quack_ffi_get_catalog / quack_ffi_free_catalog / quack_ffi_catalog_* 系列
  - 扫描接口：quack_ffi_scan_start / quack_ffi_scan_col_* / quack_ffi_scan_fetch / quack_ffi_scan_free
  - 注册接口：quack_cpp_register_storage_ext
- 相关文件路径
  - [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
  - [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
  - [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
  - [lib.rs:314-383](file://src/lib.rs#L314-L383)
  - [message.rs:1-68](file://src/message.rs#L1-L68)