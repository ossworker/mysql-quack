# URI 处理机制

<cite>
**本文档引用的文件**
- [uri.rs](file://src/uri.rs)
- [lib.rs](file://src/lib.rs)
- [attach.rs](file://src/attach.rs)
- [scan.rs](file://src/scan.rs)
- [catalog.rs](file://src/storage/catalog.rs)
- [message.rs](file://src/message.rs)
- [quack_register.cpp](file://cpp/src/quack_register.cpp)
- [quack_storage_extension.cpp](file://cpp/src/quack_storage_extension.cpp)
- [quack_storage_extension.hpp](file://cpp/src/quack_storage_extension.hpp)
- [quack.test](file://test/sql/quack.test)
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
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录](#附录)

## 简介
本文件系统性阐述 MySQL Quack 的 URI 处理机制，重点覆盖以下方面：
- URI 规范设计理念与支持格式（含 quack:remote:port、quack:local:file 等）
- IPv6 地址的特殊处理与规范化
- URI 解析算法的实现细节（地址验证、端口解析、查询参数提取、路径规范化）
- 安全考虑与错误处理策略
- 与 DuckDB ATTACH 语法的集成方式
- 提供 URI 格式示例、解析流程图、常见错误及解决方案

## 项目结构
围绕 URI 处理的相关模块分布如下：
- Rust 核心：src/uri.rs（URI 解析）、src/scan.rs（quack_query 使用 URI）、src/attach.rs（ATTACH 集成）、src/storage/catalog.rs（远程 Catalog 访问）
- C++ 扩展：cpp/src/quack_storage_extension.cpp/.hpp（DuckDB StorageExtension，支持 ATTACH 'quack:...' AS alias）
- 测试与依赖：test/sql/quack.test（基本用例）、Cargo.toml（依赖声明）

```mermaid
graph TB
subgraph "Rust 核心"
URI["src/uri.rs<br/>QuackUri 解析器"]
SCAN["src/scan.rs<br/>quack_query 使用 URI"]
ATTACH["src/attach.rs<br/>ATTACH/Detach 集成"]
CATALOG["src/storage/catalog.rs<br/>远程 Catalog 访问"]
LIB["src/lib.rs<br/>扩展入口与注册"]
MSG["src/message.rs<br/>消息协议"]
end
subgraph "C++ 扩展"
REG["cpp/src/quack_register.cpp<br/>注册 StorageExtension"]
EXT["cpp/src/quack_storage_extension.cpp/.hpp<br/>StorageExtension 实现"]
end
URI --> SCAN
URI --> ATTACH
URI --> CATALOG
ATTACH --> CATALOG
SCAN --> MSG
LIB --> REG
REG --> EXT
```

图表来源
- [uri.rs:1-132](file://src/uri.rs#L1-L132)
- [scan.rs:1-317](file://src/scan.rs#L1-L317)
- [attach.rs:1-283](file://src/attach.rs#L1-L283)
- [catalog.rs:1-200](file://src/storage/catalog.rs#L1-L200)
- [lib.rs:372-380](file://src/lib.rs#L372-L380)
- [quack_register.cpp:17-27](file://cpp/src/quack_register.cpp#L17-L27)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)

章节来源
- [uri.rs:1-132](file://src/uri.rs#L1-L132)
- [lib.rs:372-380](file://src/lib.rs#L372-L380)

## 核心组件
- QuackUri：统一的 URI 解析与标准化对象，负责前缀剥离、主机/端口解析、查询参数提取、HTTP URL 生成、本地判定等
- quack_query：基于 URI 的直接查询接口，内部使用 QuackUri 解析并建立连接
- quack_attach/quack_detach：通过 Schema + Views 实现 ATTACH 远程 DuckDB，内部同样依赖 QuackUri
- StorageExtension（C++）：使 DuckDB 原生 ATTACH 'quack:...' AS alias 语法生效，配合 Rust FFI 与 Catalog 访问

章节来源
- [uri.rs:3-132](file://src/uri.rs#L3-L132)
- [scan.rs:88-138](file://src/scan.rs#L88-L138)
- [attach.rs:83-114](file://src/attach.rs#L83-L114)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)

## 架构总览
下图展示从 DuckDB SQL 到远程 DuckDB 的调用链路，重点标注 URI 解析与安全令牌传递环节。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB SQL"
participant Ext as "Rust 扩展(lib.rs)"
participant Scan as "quack_query(scan.rs)"
participant Uri as "QuackUri(uri.rs)"
participant Msg as "消息协议(message.rs)"
participant Srv as "Quack 服务器"
DuckDB->>Ext : 调用 quack_query(uri, sql)
Ext->>Scan : 绑定参数并初始化
Scan->>Uri : 解析 URI前缀/主机/端口/查询参数
Uri-->>Scan : 返回标准化 QuackUri
Scan->>Msg : 发送 PREPARE 请求
Msg->>Srv : 二进制协议传输
Srv-->>Msg : 返回结果批次
Msg-->>Scan : 返回 PrepareResponse
Scan-->>DuckDB : 输出结果
```

图表来源
- [lib.rs:354-367](file://src/lib.rs#L354-L367)
- [scan.rs:88-138](file://src/scan.rs#L88-L138)
- [uri.rs:24-114](file://src/uri.rs#L24-L114)
- [message.rs:673-779](file://src/message.rs#L673-L779)

## 详细组件分析

### QuackUri 解析器
- 设计目标
  - 统一 DuckDB 扩展中的 URI 规范，支持 quack: 前缀与可选的 quack:// 前缀
  - 自动识别 IPv6 地址（方括号包裹）与普通主机名
  - 提取查询参数（如 token），并生成标准形式与 HTTP URL
  - 提供 is_local 判定，便于自动选择 SSL 开关
- 关键能力
  - 前缀剥离：支持 quack:// 或 quack:
  - 主机/端口解析：支持 host:port 与 [ipv6]:port 两种模式
  - 查询参数提取：仅解析 token 参数
  - HTTP URL 生成：根据是否 IPv6 与 SSL 生成 http/http+https URL
  - 标准化 URI：canonical_uri 返回 quack:host:port 格式
- 错误处理
  - 缺少前缀或主机名
  - IPv6 方括号缺失或为空
  - 端口为空或为 0
  - 端口解析失败

```mermaid
flowchart TD
Start(["开始"]) --> Trim["去除首尾空白"]
Trim --> Prefix{"是否以 quack:// 或 quack: 开头？"}
Prefix --> |否| ErrPrefix["返回错误：缺少 quack 前缀"]
Prefix --> |是| Strip["剥离前缀得到 remainder"]
Strip --> Empty{"remainder 是否为空？"}
Empty --> |是| ErrHost["返回错误：缺少主机名"]
Empty --> |否| Query["提取查询参数 token"]
Query --> IPv6{"是否以 [ 开头？"}
IPv6 --> |是| ParseIPv6["解析 [ipv6] 与可选端口"]
IPv6 --> |否| Colon{"是否包含 : 端口？"}
Colon --> |是| ParsePort["解析端口必须非 0"]
Colon --> |否| HostOnly["仅主机名"]
ParseIPv6 --> BuildHTTP["生成 http/http+https URL"]
ParsePort --> BuildHTTP
HostOnly --> BuildHTTP
BuildHTTP --> Done(["完成"])
ErrPrefix --> Done
ErrHost --> Done
```

图表来源
- [uri.rs:24-114](file://src/uri.rs#L24-L114)

章节来源
- [uri.rs:3-132](file://src/uri.rs#L3-L132)

### quack_query 与 URI 集成
- 功能概述：通过 quack_query('quack:...', 'SQL') 直接查询远程 DuckDB
- 关键流程
  - 解析 URI：QuackUri::new（默认启用 SSL，若为本地则关闭）
  - 从 URI 查询参数提取 token（若无则报错）
  - 建立连接并发送 PREPARE 请求
  - 处理初始批次与后续 FETCH 请求，直至完成
- 安全要点
  - 必须提供 token；可通过 URI 查询参数或 DuckDB Secret 提供
  - 本地访问默认关闭 SSL，远程访问默认开启 SSL

章节来源
- [scan.rs:88-138](file://src/scan.rs#L88-L138)
- [scan.rs:148-232](file://src/scan.rs#L148-L232)

### ATTACH 语法与 URI 集成
- 功能概述：quack_attach('quack:...?token=xxx', alias := 'remote') 创建本地 schema，并在其中为远程表创建视图，使 FROM remote.table 生效
- 关键流程
  - 解析 URI 并校验 token 存在
  - 连接远程 Catalog，枚举 schema/table/column 信息
  - 生成视图名（处理同名冲突），创建本地视图指向 quack_query
  - quack_detach 删除 schema 及其视图
- 与 DuckDB 原生 ATTACH 的关系
  - 通过 C++ StorageExtension 注册，使 ATTACH 'quack:...' AS alias 语法生效
  - DuckDB 侧会将路径补回 quack: 前缀后交给 Rust FFI 获取 Catalog

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB"
participant Ext as "StorageExtension"
participant FFI as "Rust FFI"
participant Cat as "QuackCatalog"
participant View as "本地视图"
DuckDB->>Ext : ATTACH 'quack : ...?token=...' AS alias
Ext->>FFI : quack_ffi_get_catalog("quack : ...")
FFI-->>Ext : 返回 Catalog 元数据
Ext->>Cat : 构造 QuackCatalog
Cat-->>DuckDB : 提供远程元数据
DuckDB->>View : 创建本地视图指向 quack_query(...)
```

图表来源
- [quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)
- [attach.rs:83-114](file://src/attach.rs#L83-L114)
- [catalog.rs:34-44](file://src/storage/catalog.rs#L34-L44)

章节来源
- [attach.rs:62-196](file://src/attach.rs#L62-L196)
- [catalog.rs:34-176](file://src/storage/catalog.rs#L34-L176)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)

### IPv6 地址的特殊处理
- 支持格式：quack:[::1]:9494
- 解析逻辑
  - 识别以 [ 开头的 IPv6 地址段
  - 寻找匹配的 ] 结束符
  - 可选解析冒号后的端口（必须非 0）
  - 生成带方括号的 HTTP URL（http://[::1]:port 或 https://[::1]:port）
- 安全注意
  - 必须提供 ] 结束符，否则视为无效
  - 空地址也视为无效

章节来源
- [uri.rs:62-81](file://src/uri.rs#L62-L81)
- [uri.rs:99-103](file://src/uri.rs#L99-L103)

### 查询参数与令牌提取
- 仅支持 token 参数，用于认证
- quack_query 要求 token 存在（URI 查询参数或 DuckDB Secret）
- quack_attach 要求 token 存在（URI 查询参数）
- quack_serve 生成随机 token 并通过输出列返回

章节来源
- [uri.rs:40-56](file://src/uri.rs#L40-L56)
- [scan.rs:103-107](file://src/scan.rs#L103-L107)
- [attach.rs:93-94](file://src/attach.rs#L93-L94)
- [lib.rs:130-163](file://src/lib.rs#L130-L163)

### 与 DuckDB ATTACH 语法的集成
- Rust 扩展入口在初始化时注册 StorageExtension
- C++ StorageExtension 实现 ATTACH 回调，将 DuckDB 传入的路径补回 quack: 前缀后交由 Rust FFI 获取 Catalog
- 该机制使用户可以直接使用 DuckDB 原生 ATTACH 语法

章节来源
- [lib.rs:372-380](file://src/lib.rs#L372-L380)
- [quack_register.cpp:17-27](file://cpp/src/quack_register.cpp#L17-L27)
- [quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)

## 依赖关系分析
- Rust 层
  - uri.rs 被 scan.rs、attach.rs、storage/catalog.rs 引用
  - message.rs 为通信协议层，被 scan.rs、storage/catalog.rs 使用
  - lib.rs 负责扩展注册，间接依赖 C++ StorageExtension
- C++ 层
  - StorageExtension 注册到 DuckDB 配置，回调中调用 Rust FFI 获取 Catalog

```mermaid
graph LR
URI["QuackUri(uri.rs)"] --> SCAN["quack_query(scan.rs)"]
URI --> ATTACH["quack_attach/attach.rs"]
URI --> CAT["QuackCatalog(storage/catalog.rs)"]
MSG["message.rs"] --> SCAN
MSG --> CAT
LIB["lib.rs"] --> REG["quack_register.cpp"]
REG --> EXT["quack_storage_extension.cpp"]
```

图表来源
- [uri.rs:1-132](file://src/uri.rs#L1-L132)
- [scan.rs:1-317](file://src/scan.rs#L1-L317)
- [attach.rs:1-283](file://src/attach.rs#L1-L283)
- [catalog.rs:1-200](file://src/storage/catalog.rs#L1-L200)
- [message.rs:1-800](file://src/message.rs#L1-L800)
- [lib.rs:372-380](file://src/lib.rs#L372-L380)
- [quack_register.cpp:17-27](file://cpp/src/quack_register.cpp#L17-L27)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)

章节来源
- [lib.rs:372-380](file://src/lib.rs#L372-L380)
- [quack_register.cpp:17-27](file://cpp/src/quack_register.cpp#L17-L27)
- [quack_storage_extension.cpp:15-41](file://cpp/src/quack_storage_extension.cpp#L15-L41)

## 性能考量
- 连接复用：QuackClientConnection 提供客户端缓存，减少重复握手开销
- 批次传输：PrepareResponse 可携带初始批次，后续通过 FETCH 分页拉取
- 线程安全：全局服务器注册表使用互斥锁保护，避免并发冲突
- 本地判定：is_local 自动切换 SSL，减少不必要的 TLS 握手

章节来源
- [scan.rs:61-96](file://src/scan.rs#L61-L96)
- [scan.rs:148-232](file://src/scan.rs#L148-L232)
- [lib.rs:38-45](file://src/lib.rs#L38-L45)

## 故障排查指南
- 常见错误与原因
  - 缺少 quack 前缀：URI 必须以 quack:// 或 quack: 开头
  - 缺少主机名：remainder 为空
  - IPv6 缺少方括号或地址为空：解析失败
  - 端口为空或为 0：端口无效
  - 端口解析失败：非数字或超出范围
  - 缺少 token：quack_query 与 quack_attach 要求 token
  - 服务器已存在：quack_serve 重复监听同一地址
- 解决方案
  - 确保 URI 格式正确（含前缀与主机/端口）
  - IPv6 使用方括号包裹地址
  - 为远程访问提供 token（URI 查询参数或 DuckDB Secret）
  - 避免重复监听相同地址
  - 使用 quack_server_list 检查当前活跃服务器状态

章节来源
- [uri.rs:24-114](file://src/uri.rs#L24-L114)
- [scan.rs:96-107](file://src/scan.rs#L96-L107)
- [attach.rs:93-94](file://src/attach.rs#L93-L94)
- [lib.rs:138-144](file://src/lib.rs#L138-L144)
- [quack.test:13-21](file://test/sql/quack.test#L13-L21)

## 结论
MySQL Quack 的 URI 处理机制以 QuackUri 为核心，统一了多种 URI 格式与解析细节，确保在不同场景（直接查询、ATTACH、本地/远程访问）下的一致行为。通过严格的错误处理与安全令牌机制，结合 DuckDB 原生 ATTACH 语法与 C++ StorageExtension 的深度集成，实现了灵活、安全且高性能的远程 DuckDB 访问体验。

## 附录

### URI 格式示例
- quack:localhost:9494
- quack:127.0.0.1:9494
- quack:[::1]:9494
- quack:example.com:9494?token=xxx
- quack://example.com:9494?token=xxx

章节来源
- [uri.rs:24-114](file://src/uri.rs#L24-L114)
- [scan.rs:96-107](file://src/scan.rs#L96-L107)
- [attach.rs:93-94](file://src/attach.rs#L93-L94)

### 与 DuckDB ATTACH 的集成步骤
- 注册 StorageExtension：扩展入口在初始化时调用 C++ 注册函数
- DuckDB 侧 ATTACH：用户输入 ATTACH 'quack:...?token=...' AS alias
- C++ 回调：StorageExtension 将路径补回 quack: 前缀并调用 Rust FFI 获取 Catalog
- Rust FFI：返回远程 Catalog 元数据，供 DuckDB 使用

章节来源
- [lib.rs:372-380](file://src/lib.rs#L372-L380)
- [quack_register.cpp:17-27](file://cpp/src/quack_register.cpp#L17-L27)
- [quack_storage_extension.cpp:15-31](file://cpp/src/quack_storage_extension.cpp#L15-L31)