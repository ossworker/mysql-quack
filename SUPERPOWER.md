# mysql-quack Superpower

## 项目定位

mysql-quack 是一个 DuckDB 可加载扩展（`.duckdb_extension`），它让 DuckDB 客户端能够通过自定义的 **Quack 二进制协议** 连接到远程数据库服务端，实现 `ATTACH` 语法级别的远程数据访问。

核心场景：
- DuckDB 客户端 `ATTACH 'quack:remote-host:9494?token=xxx' AS remote` 后，可以像访问本地表一样查询远程数据
- 支持 `SELECT * FROM remote.main.users` 这种原生 DuckDB 语法
- 服务端可同时支持 DuckDB 和 MySQL 两种后端

## 核心能力矩阵

| 能力 | 实现方式 | 状态 |
|------|---------|------|
| 远程查询 | `quack_query(uri, sql)` 表函数 | 可用 |
| 原生 ATTACH | `ATTACH 'quack:...' AS alias (TYPE quack)` | 可用 |
| Schema+View 挂载 | `quack_attach(uri, alias)` 表函数 | 可用 |
| 数据写入 | `AppendRequest` 协议消息 + 批量插入 | 可用 |
| 服务端多后端 | Spring Boot + DuckDB/MySQL 切换 | 可用 |
| Catalog 自动发现 | `information_schema` 查询 + 本地 View 创建 | 可用 |

## 技术架构

```
DuckDB Client (Rust Extension)
  ├── quack_query()        → 直接查询远程
  ├── quack_attach()       → 创建 Schema + Views
  ├── ATTACH syntax        → C++ StorageExtension
  └── FFI Bridge
        ↓
  Quack Binary Protocol (HTTP POST)
        ↓
Spring Boot Server (Java)
  ├── QuackProtocolService → 消息路由 / SQL 执行
  ├── DuckDbConfig         → DuckDB 共享连接 (duplicate())
  └── QueryController      → REST API (/api/v1/query, /execute)
```

## 关键技术决策

### 1. DuckDB 共享内存数据库

每个 quack session 通过 `DuckDBConnection.duplicate()` 派生连接，所有连接共享同一个 `:memory:` 数据库实例，避免数据隔离问题。

### 2. MySQL Catalog SQL 重写

Rust 扩展发送的 catalog 查询使用 DuckDB 专有函数（`duckdb_tables()`、`duckdb_views()`、`ORDER BY ALL`）。服务端通过 `rewriteCatalogSqlForMysql()` 拦截并转换为 MySQL 兼容 SQL。

### 3. 二进制协议（Little-Endian）

自定义二进制协议替代 JSON/文本协议，减少序列化开销。消息格式：

```
[Header Block] [Body Block]
  每块: [4字节 payload 长度 LE][payload]
```

### 4. Rust + C++ 混合扩展

- Rust 实现核心业务逻辑（VTab、消息协议、HTTP 客户端）
- C++ 实现 DuckDB StorageExtension（`ATTACH` 语法支持）
- 通过 FFI（`extern "C"`）桥接

## 构建要求

| 组件 | 版本 |
|------|------|
| DuckDB | v1.5.3 |
| Rust | 2021 edition |
| Java | 17+ |
| Spring Boot | 3.4.5 |

加载扩展时必须使用 `duckdb -unsigned` 或设置 `allow_unsigned_extensions`。
