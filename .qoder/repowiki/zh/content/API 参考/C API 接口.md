# C API 接口

<cite>
**本文引用的文件**
- [quack_ffi.hpp](file://cpp/src/quack_ffi.hpp)
- [ffi.rs](file://src/ffi.rs)
- [quack_register.cpp](file://cpp/src/quack_register.cpp)
- [quack_storage_extension.cpp](file://cpp/src/quack_storage_extension.cpp)
- [quack_storage_extension.hpp](file://cpp/src/quack_storage_extension.hpp)
- [lib.rs](file://src/lib.rs)
- [Cargo.toml](file://Cargo.toml)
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
本文件系统化梳理了 MySQL Quack 项目中的 C API 接口，重点覆盖：
- Rust 与 C++ 之间的 FFI 接口函数：quack_init_c_api() 扩展初始化函数、quack_cpp_register_storage_ext() 存储扩展注册函数等的函数签名、参数说明、返回值与行为。
- 调用约定、内存管理规则与线程安全特性。
- C/C++ 代码示例路径，展示正确的调用方式、错误处理与资源清理。
- C API 与 Rust API 的对应关系与互操作机制。
- 编译链接要求与平台兼容性。

## 项目结构
该项目采用“Rust 实现核心逻辑 + C++ 承载 DuckDB 扩展框架”的混合架构。关键目录与文件如下：
- cpp/src：C++ 扩展实现与 FFI 声明，包含存储扩展注册、桥接头文件等。
- src：Rust 核心库，导出为 cdylib/staticlib，提供 C API 入口与 FFI 实现。
- cpp/include：DuckDB C API 头文件，定义扩展接口与类型。
- Cargo.toml：构建配置，声明生成 cdylib 与静态库。

```mermaid
graph TB
subgraph "Rust 核心"
RLib["src/lib.rs<br/>quack_init_c_api()"]
RFFI["src/ffi.rs<br/>Rust FFI 实现"]
end
subgraph "C++ 扩展层"
CExt["cpp/src/quack_storage_extension.cpp<br/>StorageExtension 实现"]
CReg["cpp/src/quack_register.cpp<br/>quack_cpp_register_storage_ext()"]
CFFI["cpp/src/quack_ffi.hpp<br/>C++ FFI 声明"]
end
subgraph "DuckDB C API"
DAPI["cpp/include/duckdb.h<br/>DuckDB C API 类型与约定"]
end
RLib --> RFFI
RLib --> CReg
CExt --> CFFI
CReg --> DAPI
RFFI --> DAPI
```

**图表来源**
- [lib.rs:388-414](file://src/lib.rs#L388-L414)
- [ffi.rs:526-536](file://src/ffi.rs#L526-L536)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [duckdb.h:1-800](file://cpp/include/duckdb.h#L1-L800)

**章节来源**
- [Cargo.toml:6-8](file://Cargo.toml#L6-L8)
- [lib.rs:310-383](file://src/lib.rs#L310-L383)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [duckdb.h:1-800](file://cpp/include/duckdb.h#L1-L800)

## 核心组件
本节聚焦 C API 的关键函数与职责：
- quack_init_c_api()：DuckDB 加载扩展时的入口，负责初始化扩展 API、预创建连接池、注册表函数，并调用 C++ 函数注册 StorageExtension。
- quack_cpp_register_storage_ext()：在 C++ 层将自定义 StorageExtension 注册到 DuckDB 的 DBConfig。
- Rust FFI：提供两类能力
  - 目录元数据获取与遍历（catalog FFI）
  - 远程扫描执行与分块拉取（scan FFI）

上述函数均以 C 调用约定导出，参数与返回值遵循 DuckDB C API 的类型与生命周期约定。

**章节来源**
- [lib.rs:388-414](file://src/lib.rs#L388-L414)
- [lib.rs:318-383](file://src/lib.rs#L318-L383)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)

## 架构总览
下图展示了从 DuckDB 加载扩展到完成注册与功能可用的关键交互流程。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 引擎"
participant RustEntry as "Rust : quack_init_c_api()"
participant CppReg as "C++ : quack_cpp_register_storage_ext()"
participant DBConfig as "DuckDB : DBConfig"
DuckDB->>RustEntry : 调用扩展入口
RustEntry->>RustEntry : 初始化扩展 API
RustEntry->>CppReg : 传递 db 指针与扩展名
CppReg->>DBConfig : StorageExtension : : Register(...)
DBConfig-->>CppReg : 注册成功/失败
CppReg-->>RustEntry : 返回状态码
RustEntry-->>DuckDB : 返回初始化结果
```

**图表来源**
- [lib.rs:388-414](file://src/lib.rs#L388-L414)
- [lib.rs:374-380](file://src/lib.rs#L374-L380)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)

## 详细组件分析

### 组件一：扩展初始化与注册（quack_init_c_api 与 quack_cpp_register_storage_ext）
- 功能概述
  - quack_init_c_api()：作为 DuckDB 扩展入口，负责：
    - 初始化扩展 API（duckdb_rs_extension_api_init）
    - 预创建 DuckDB 连接池（避免跨线程 duckdb_connect 限制）
    - 注册表函数（如 quack_query、quack_serve、quack_stop、quack_server_list、quack_attach/detach）
    - 调用 quack_cpp_register_storage_ext() 将 StorageExtension 注册到 DuckDB
  - quack_cpp_register_storage_ext()：在 C++ 层将 QuackStorageExtension 注册到 DuckDB 的 DBConfig，使 ATTACH 'quack:...' 语法生效。

- 函数签名与参数说明
  - quack_init_c_api(info, access) -> bool
    - info：duckdb_extension_info 指针，扩展信息句柄
    - access：duckdb_extension_access 指针，访问扩展 API 的函数指针集合
    - 返回：初始化成功与否
  - quack_cpp_register_storage_ext(db_ptr, ext_name) -> int32_t
    - db_ptr：duckdb_database 指针（即 DuckDB*）
    - ext_name：扩展名字符串（C 字符串）
    - 返回：0 表示成功，非 0 表示失败

- 调用约定与线程安全
  - 调用约定：extern "C"，参数与返回值为 C 原生类型
  - 线程安全：Rust 初始化阶段预创建连接池并在主线程中完成，避免跨线程 duckdb_connect 限制；后续通过连接池复用连接

- 错误处理与资源清理
  - 若注册 StorageExtension 失败，会输出警告信息，但不影响其他功能
  - 连接池中的连接由 Rust 管理，无需外部释放

**章节来源**
- [lib.rs:388-414](file://src/lib.rs#L388-L414)
- [lib.rs:318-383](file://src/lib.rs#L318-L383)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)

### 组件二：目录元数据 FFI（Catalog FFI）
- 功能概述
  - 通过 Rust FFI 提供远程 DuckDB 目录元数据的获取与遍历能力，供 C++ StorageExtension 使用
  - 包括模式数、模式名、表数、表名、列数、列名与列类型等查询接口

- 函数族与行为
  - quack_ffi_get_catalog(uri) -> QuackFFICatalog*
    - 成功返回不透明句柄，失败返回空指针
  - quack_ffi_free_catalog(catalog)
    - 释放目录句柄
  - quack_ffi_catalog_schema_count(catalog) -> int32_t
  - quack_ffi_catalog_schema_name(catalog, schema_idx) -> const char*
  - quack_ffi_catalog_table_count(catalog, schema_idx) -> int32_t
  - quack_ffi_catalog_table_name(catalog, schema_idx, table_idx) -> const char*
  - quack_ffi_catalog_col_count(catalog, schema_idx, table_idx) -> int32_t
  - quack_ffi_catalog_col_name(catalog, schema_idx, table_idx, col_idx) -> const char*
  - quack_ffi_catalog_col_type(catalog, schema_idx, table_idx, col_idx) -> const char*

- 内存管理与生命周期
  - 返回的字符串指针指向内部存储，随目录句柄释放而失效
  - 调用方需在使用后及时释放目录句柄

- 线程安全
  - Rust 端对句柄进行安全封装，C++ 调用时需确保生命周期管理正确

**章节来源**
- [quack_ffi.hpp:17-45](file://cpp/src/quack_ffi.hpp#L17-L45)
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)

### 组件三：扫描执行 FFI（Scan FFI）
- 功能概述
  - 通过 Rust FFI 提供远程查询的准备、列信息获取与分块数据拉取能力
  - 适用于流式读取大量结果集

- 函数族与行为
  - quack_ffi_scan_start(uri, sql) -> QuackScanResult*
    - 成功返回不透明句柄，失败返回空指针
  - quack_ffi_scan_col_count(result) -> int32_t
  - quack_ffi_scan_col_name(result, col_idx) -> const char*
  - quack_ffi_scan_col_type(result, col_idx) -> const char*
  - quack_ffi_scan_fetch(result, max_rows, out_values, out_ownerships) -> int32_t
    - 返回本次拉取的行数（0 表示结束）
    - out_values 为按行优先填充的字符串指针数组
    - out_ownerships 当前版本参数存在但未使用，返回值为占位
  - quack_ffi_scan_free(result)
    - 释放扫描结果句柄

- 内存管理与生命周期
  - 返回的字符串指针由 Rust 保持有效直至下次调用或释放
  - 调用方负责分配 out_values 缓冲区（大小为 max_rows × 列数）
  - 调用方不得释放返回的字符串指针

- 线程安全
  - Rust 端内部使用互斥锁保护数据队列，保证并发安全

- 数据类型映射
  - Rust 端将内部值转换为字符串表示，Blob 类型编码为十六进制字符串

**章节来源**
- [quack_ffi.hpp:46-71](file://cpp/src/quack_ffi.hpp#L46-L71)
- [ffi.rs:297-524](file://src/ffi.rs#L297-L524)

### 组件四：StorageExtension 与 C++ 互操作
- 功能概述
  - QuackStorageExtension 在 ATTACH 流程中被调用，通过 Rust FFI 获取远程目录元数据并构造本地 Catalog
  - 通过 quack_cpp_register_storage_ext() 注册到 DuckDB

- 关键流程
  - DuckDB 调用 StorageExtension::Attach
  - 附加逻辑调用 quack_ffi_get_catalog 获取目录元数据
  - 构造 QuackCatalog 并返回给 DuckDB

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB"
participant Ext as "QuackStorageExtension"
participant CppFFI as "C++ FFI"
participant RustFFI as "Rust FFI"
participant Remote as "远程 DuckDB"
DuckDB->>Ext : Attach(path, options)
Ext->>CppFFI : quack_ffi_get_catalog("quack : " + path)
CppFFI->>RustFFI : 调用 quack_ffi_get_catalog
RustFFI->>Remote : 连接并获取目录元数据
Remote-->>RustFFI : 返回目录信息
RustFFI-->>CppFFI : 返回目录句柄
CppFFI-->>Ext : 返回目录句柄
Ext->>Ext : 构造 QuackCatalog
Ext-->>DuckDB : 返回 Catalog
```

**图表来源**
- [quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)
- [quack_ffi.hpp:17-30](file://cpp/src/quack_ffi.hpp#L17-L30)
- [ffi.rs:61-129](file://src/ffi.rs#L61-L129)

**章节来源**
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)
- [quack_storage_extension.hpp:12-15](file://cpp/src/quack_storage_extension.hpp#L12-L15)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)

## 依赖关系分析
- Rust 侧
  - 通过 #[no_mangle] 与 extern "C" 导出 FFI 函数
  - 以 cdylib 形式发布，供 C/C++ 调用
- C++ 侧
  - 通过 quack_ffi.hpp 声明 Rust FFI
  - 通过 quack_register.cpp 调用 quack_cpp_register_storage_ext() 完成注册
- DuckDB C API
  - 通过 duckdb.h 提供类型、状态码与扩展接口约定

```mermaid
graph LR
Rust["Rust: src/ffi.rs"] --> |导出| CAPI["C API 头文件<br/>cpp/src/quack_ffi.hpp"]
Rust --> |注册| DuckDB["DuckDB C API<br/>cpp/include/duckdb.h"]
Cpp["C++: cpp/src/quack_register.cpp"] --> |调用| Rust
Cpp --> |包含| CAPI
DuckDB --> |约束| Cpp
```

**图表来源**
- [ffi.rs:526-536](file://src/ffi.rs#L526-L536)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [duckdb.h:1-800](file://cpp/include/duckdb.h#L1-L800)

**章节来源**
- [Cargo.toml:6-8](file://Cargo.toml#L6-L8)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [duckdb.h:1-800](file://cpp/include/duckdb.h#L1-L800)

## 性能考量
- 连接池预创建：在扩展初始化阶段预创建固定数量的连接，减少后续并发场景下的连接开销与线程限制问题。
- 分块拉取：扫描接口采用分块拉取策略，降低单次内存占用，提升大结果集处理效率。
- 字符串转换：将内部值统一转换为字符串表示，便于跨语言传输，但会带来额外的编码成本（如 Blob 十六进制编码）。

[本节为通用指导，不直接分析具体文件]

## 故障排查指南
- 初始化失败
  - 检查 quack_init_c_api() 返回值与错误设置回调
  - 确认扩展 API 初始化成功（duckdb_rs_extension_api_init）
- 注册失败
  - quack_cpp_register_storage_ext() 返回非零值时会输出警告，ATTACH 语法可能不可用
  - 检查 db_ptr 是否为空以及扩展名是否有效
- 目录元数据获取失败
  - quack_ffi_get_catalog() 返回空指针，检查 URI 格式与鉴权令牌
- 扫描执行异常
  - quack_ffi_scan_start() 返回空指针，确认 SQL 与 URI 正确性
  - quack_ffi_scan_fetch() 返回 0 时需判断是否已结束或发生错误
- 内存与生命周期
  - 严格遵守句柄释放规则：目录句柄与扫描结果句柄必须在使用完毕后释放
  - 不要释放由 Rust 返回的字符串指针

**章节来源**
- [lib.rs:388-414](file://src/lib.rs#L388-L414)
- [lib.rs:374-380](file://src/lib.rs#L374-L380)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [ffi.rs:297-524](file://src/ffi.rs#L297-L524)

## 结论
本 C API 接口通过 Rust 与 C++ 的紧密协作，实现了：
- DuckDB 扩展的稳定初始化与注册
- 远程目录元数据的高效获取与遍历
- 大规模结果集的流式扫描与分块拉取
- 清晰的内存管理与错误处理机制

建议在生产环境中：
- 使用连接池复用连接，避免频繁创建销毁
- 正确管理句柄生命周期，防止内存泄漏
- 在调用方实现完善的错误处理与重试逻辑

[本节为总结性内容，不直接分析具体文件]

## 附录

### A. C API 函数清单与说明
- quack_init_c_api(info, access) -> bool
  - 作用：扩展入口，初始化 API、注册表函数、注册 StorageExtension
  - 参数：info、access 为 DuckDB 扩展接口指针
  - 返回：初始化成功与否
- quack_cpp_register_storage_ext(db_ptr, ext_name) -> int32_t
  - 作用：将 QuackStorageExtension 注册到 DuckDB DBConfig
  - 参数：db_ptr 为 DuckDB*，ext_name 为扩展名
  - 返回：0 表示成功
- 目录元数据 FFI（C++ 调用 Rust）
  - quack_ffi_get_catalog(uri) -> QuackFFICatalog*
  - quack_ffi_free_catalog(catalog)
  - quack_ffi_catalog_schema_count(catalog) -> int32_t
  - quack_ffi_catalog_schema_name(catalog, schema_idx) -> const char*
  - quack_ffi_catalog_table_count(catalog, schema_idx) -> int32_t
  - quack_ffi_catalog_table_name(catalog, schema_idx, table_idx) -> const char*
  - quack_ffi_catalog_col_count(catalog, schema_idx, table_idx) -> int32_t
  - quack_ffi_catalog_col_name(catalog, schema_idx, table_idx, col_idx) -> const char*
  - quack_ffi_catalog_col_type(catalog, schema_idx, table_idx, col_idx) -> const char*
- 扫描执行 FFI（C++ 调用 Rust）
  - quack_ffi_scan_start(uri, sql) -> QuackScanResult*
  - quack_ffi_scan_col_count(result) -> int32_t
  - quack_ffi_scan_col_name(result, col_idx) -> const char*
  - quack_ffi_scan_col_type(result, col_idx) -> const char*
  - quack_ffi_scan_fetch(result, max_rows, out_values, out_ownerships) -> int32_t
  - quack_ffi_scan_free(result)

**章节来源**
- [lib.rs:388-414](file://src/lib.rs#L388-L414)
- [quack_register.cpp:17-28](file://cpp/src/quack_register.cpp#L17-L28)
- [quack_ffi.hpp:17-75](file://cpp/src/quack_ffi.hpp#L17-L75)
- [ffi.rs:61-136](file://src/ffi.rs#L61-L136)
- [ffi.rs:297-524](file://src/ffi.rs#L297-L524)

### B. 调用约定、内存管理与线程安全
- 调用约定
  - 所有导出函数均为 extern "C"，参数与返回值为 C 原生类型
- 内存管理
  - 句柄类对象（目录、扫描结果）由 Rust Box 包装并通过裸指针暴露，需由调用方在合适时机释放
  - 字符串指针由 Rust 保持有效，调用方不得释放
- 线程安全
  - 初始化阶段预创建连接池，避免跨线程 duckdb_connect 限制
  - 扫描接口内部使用互斥锁保护数据队列

**章节来源**
- [ffi.rs:42-57](file://src/ffi.rs#L42-L57)
- [ffi.rs:438-524](file://src/ffi.rs#L438-L524)
- [lib.rs:337-349](file://src/lib.rs#L337-L349)

### C. 编译链接与平台兼容性
- 构建产物
  - cdylib：用于动态加载的共享库
  - staticlib：用于静态链接
- 平台与工具链
  - DuckDB C API 头文件提供 Windows 与 Unix 的导出/导入宏，确保跨平台符号可见性
  - 扩展构建需满足 DuckDB loadable extension 的要求

**章节来源**
- [Cargo.toml:6-8](file://Cargo.toml#L6-L8)
- [duckdb.h:16-43](file://cpp/include/duckdb.h#L16-L43)