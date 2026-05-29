# quack_query() 查询函数

<cite>
**本文档引用的文件**
- [src/lib.rs](file://src/lib.rs)
- [src/scan.rs](file://src/scan.rs)
- [src/client.rs](file://src/client.rs)
- [src/message.rs](file://src/message.rs)
- [src/uri.rs](file://src/uri.rs)
- [cpp/src/quack_table_entry.cpp](file://cpp/src/quack_table_entry.cpp)
- [cpp/src/quack_table_entry.hpp](file://cpp/src/quack_table_entry.hpp)
- [Cargo.toml](file://Cargo.toml)
- [test/sql/quack.test](file://test/sql/quack.test)
</cite>

## 目录
1. [简介](#简介)
2. [SQL 调用语法](#sql-调用语法)
3. [参数规范](#参数规范)
4. [工作原理](#工作原理)
5. [数据类型映射](#数据类型映射)
6. [使用示例](#使用示例)
7. [错误处理](#错误处理)
8. [性能优化](#性能优化)
9. [内存管理](#内存管理)
10. [常见场景和最佳实践](#常见场景和最佳实践)
11. [架构概览](#架构概览)
12. [故障排除指南](#故障排除指南)
13. [结论](#结论)

## 简介

`quack_query()` 是一个 DuckDB 表函数，允许用户直接查询远程 DuckDB 实例。该函数通过 HTTP 协议与远程服务器通信，执行 SQL 查询并将结果集流式传输回本地 DuckDB 实例。这是 Quack 扩展的核心功能之一，实现了跨进程、跨机器的数据访问能力。

## SQL 调用语法

```sql
SELECT * FROM quack_query(uri VARCHAR, sql VARCHAR)
```

### 函数签名
- **函数名**: `quack_query`
- **返回类型**: 表（动态列结构）
- **参数数量**: 2 个必需参数

### 参数规范

#### uri (VARCHAR) - 必需
- **类型**: VARCHAR
- **格式**: `quack:host:port` 或 `quack://host:port`
- **默认值**: 无
- **验证规则**:
  - 必须以 `quack:` 或 `quack://` 开头
  - 支持 IPv4、IPv6 和主机名
  - 端口号必须为 1-65535 的有效数字
  - 支持查询字符串参数 `?token=xxx`
  - 本地连接自动启用 SSL 检测

**示例**:
```sql
-- 基本本地连接
SELECT * FROM quack_query('quack:localhost', 'SELECT 1')

-- 指定端口
SELECT * FROM quack_query('quack:localhost:9494', 'SELECT * FROM users')

-- 远程连接
SELECT * FROM quack_query('quack:192.168.1.100:9494', 'SELECT COUNT(*) FROM orders')

-- 使用 token 认证
SELECT * FROM quack_query('quack:localhost:9494?token=my_secret_token', 'SELECT * FROM sensitive_data')
```

#### sql (VARCHAR) - 必需
- **类型**: VARCHAR
- **格式**: 标准 SQL 查询语句
- **默认值**: 无
- **验证规则**:
  - 必须是有效的 SQL 查询
  - 支持所有标准 SQL 语法
  - 支持参数化查询（通过 DuckDB 参数绑定）
  - 不支持 DDL 语句（仅支持查询）

**示例**:
```sql
-- 基本查询
SELECT * FROM quack_query('quack:localhost', 'SELECT id, name FROM users WHERE age > 18')

-- 复杂查询
SELECT department, COUNT(*) as employee_count, AVG(salary) as avg_salary
FROM quack_query('quack:localhost', 'SELECT department, salary FROM employees')
GROUP BY department

-- 参数化查询
SELECT * FROM quack_query('quack:localhost', 'SELECT * FROM products WHERE price BETWEEN ? AND ?')
```

## 工作原理

### 整体流程

```mermaid
sequenceDiagram
participant DuckDB as DuckDB 引擎
participant VTab as QuackQueryVTab
participant Client as QuackClient
participant Server as QuackServer
participant RemoteDB as 远程 DuckDB
DuckDB->>VTab : 调用 quack_query(uri, sql)
VTab->>VTab : 解析 URI 和验证 token
VTab->>Client : 建立 HTTP 连接
Client->>Server : CONNECTION_REQUEST
Server-->>Client : CONNECTION_RESPONSE
Client->>Server : PREPARE_REQUEST(sql)
Server->>RemoteDB : 执行查询
RemoteDB-->>Server : 查询结果 + 列定义
Server-->>Client : PREPARE_RESPONSE(列类型, 初始批次)
Client-->>VTab : 返回列定义和初始数据
loop 流式获取数据
VTab->>Client : func() 调用
alt 有初始批次
Client-->>VTab : 返回初始批次数据
else 需要更多数据
VTab->>Client : FETCH_REQUEST(uuid)
Client->>Server : FETCH_REQUEST(uuid)
Server->>RemoteDB : 获取下一批数据
RemoteDB-->>Server : 下一批数据
Server-->>Client : FETCH_RESPONSE(数据批次)
Client-->>VTab : 返回数据批次
end
VTab->>DuckDB : 写入 DataChunk
end
```

**图表来源**
- [src/scan.rs:88-240](file://src/scan.rs#L88-L240)
- [src/client.rs:134-151](file://src/client.rs#L134-L151)

### 详细步骤分解

#### 1. 参数绑定阶段
- DuckDB 调用 `QuackQueryVTab::bind()`
- 解析并验证 `uri` 参数格式
- 从 URI 中提取 `token` 认证信息
- 建立到远程服务器的连接

#### 2. 连接建立阶段
- 使用 `connect_to_server()` 建立 HTTP 连接
- 发送 `CONNECTION_REQUEST` 消息
- 验证服务器响应和版本兼容性

#### 3. 查询准备阶段
- 发送 `PREPARE_REQUEST(sql)` 到远程服务器
- 服务器执行 SQL 解析和编译
- 返回 `PREPARE_RESPONSE` 包含：
  - 列定义（名称和类型）
  - 初始数据批次
  - 结果 UUID（用于后续分页）
  - 是否需要更多数据的标志

#### 4. 数据流式传输阶段
- DuckDB 调用 `QuackQueryVTab::func()` 获取数据
- 优先使用初始批次数据
- 当需要更多数据时，发送 `FETCH_REQUEST(uuid)`
- 服务器返回下一批数据或标记完成

**章节来源**
- [src/scan.rs:88-240](file://src/scan.rs#L88-L240)
- [src/client.rs:134-151](file://src/client.rs#L134-L151)

## 数据类型映射

### 类型转换表

| DuckDB LogicalType | 本地类型映射 | 远程类型 | 备注 |
|-------------------|-------------|----------|------|
| Boolean | bool | Boolean |  |
| Tinyint | i8 | Integer |  |
| Smallint | i16 | Integer |  |
| Integer | i32 | Integer |  |
| Bigint | i64 | Integer |  |
| Utinyint | u8 | Integer |  |
| Usmallint | u16 | Integer |  |
| Uinteger | u32 | Integer |  |
| Ubigint | u64 | Integer |  |
| Float | f32 | Float |  |
| Double | f64 | Double |  |
| Timestamp | timestamp | Timestamp |  |
| TimestampS | timestamp | Timestamp | 秒精度 |
| TimestampMs | timestamp | Timestamp | 毫秒精度 |
| TimestampNs | timestamp | Timestamp | 纳秒精度 |
| Date | date | Date |  |
| Time | time | Time |  |
| Hugeint | i128 | Integer | 高位+低位组合 |
| Varchar | string | String |  |
| Blob | bytes | Bytes |  |

### 类型处理逻辑

```mermaid
flowchart TD
Start([开始类型转换]) --> CheckType{检查 DuckDB 类型}
CheckType --> |Boolean| BoolType["设置为 bool"]
CheckType --> |Tinyint/Smallint/Integer/Bigint| IntType["设置为整数类型"]
CheckType --> |Utinyint/Usmallint/Uinteger/Ubigint| UIntType["设置为无符号整数类型"]
CheckType --> |Float/Double| FloatType["设置为浮点类型"]
CheckType --> |Timestamp/TimestampS/TimestampMs/TimestampNs| TSType["设置为 timestamp"]
CheckType --> |Date/Time| DateType["设置为 date/time"]
CheckType --> |Hugeint| HugeType["设置为 i128"]
CheckType --> |Blob| BlobType["设置为 bytes"]
CheckType --> |其他| VarType["设置为 varchar"]
BoolType --> End([完成])
IntType --> End
UIntType --> End
FloatType --> End
TSType --> End
DateType --> End
HugeType --> End
BlobType --> End
VarType --> End
```

**图表来源**
- [src/scan.rs:25-48](file://src/scan.rs#L25-L48)

**章节来源**
- [src/scan.rs:25-48](file://src/scan.rs#L25-L48)
- [src/message.rs:72-103](file://src/message.rs#L72-L103)

## 使用示例

### 基本查询示例

#### 1. 本地查询
```sql
-- 查询本地数据库中的表
SELECT * FROM quack_query('quack:localhost', 'SELECT * FROM users LIMIT 10');

-- 复杂聚合查询
SELECT category, COUNT(*) as count, AVG(price) as avg_price
FROM quack_query('quack:localhost', 'SELECT category, price FROM products')
GROUP BY category;
```

#### 2. 远程查询
```sql
-- 查询远程数据库
SELECT order_id, customer_name, order_date
FROM quack_query('quack:192.168.1.100:9494', 'SELECT o.id, c.name, o.date FROM orders o JOIN customers c ON o.customer_id = c.id');

-- 带条件的查询
SELECT *
FROM quack_query('quack:remote-db.example.com:9494', 'SELECT * FROM sales WHERE sale_date >= ''2024-01-01''');
```

### 参数化查询示例

#### 1. 使用 DuckDB 参数绑定
```sql
-- 参数化查询（推荐）
SELECT *
FROM quack_query('quack:localhost', 'SELECT * FROM employees WHERE department = ? AND salary > ?')
LIMIT 100;

-- 多参数查询
SELECT *
FROM quack_query('quack:localhost', 'SELECT * FROM products WHERE price BETWEEN ? AND ? AND category = ?')
LIMIT 500;
```

#### 2. 动态 SQL 组合
```sql
-- 使用变量构建查询
SET @sql = 'SELECT id, name, email FROM users WHERE created_date >= ''2024-01-01'' AND status = ''active''';
SELECT * FROM quack_query('quack:localhost', @sql);
```

### 错误处理示例

#### 1. 基本错误处理
```sql
-- 捕获连接错误
BEGIN TRY
    SELECT * FROM quack_query('quack:nonexistent:9494', 'SELECT 1');
END TRY
BEGIN CATCH
    SELECT ERROR_MESSAGE() as error;
END CATCH;
```

#### 2. 认证错误处理
```sql
-- 无 token 连接失败
SELECT * FROM quack_query('quack:localhost:9494', 'SELECT 1');
-- 错误: No authentication token found...

-- 正确的带 token 连接
SELECT * FROM quack_query('quack:localhost:9494?token=your_token', 'SELECT 1');
```

### 性能优化示例

#### 1. 结果集大小控制
```sql
-- 限制结果集大小
SELECT * FROM quack_query('quack:localhost', 'SELECT * FROM large_table ORDER BY id LIMIT 1000');

-- 分批处理大数据集
WITH batches AS (
    SELECT *, ROW_NUMBER() OVER (ORDER BY id) as rn
    FROM quack_query('quack:localhost', 'SELECT id, data FROM big_table')
)
SELECT * FROM batches WHERE rn BETWEEN 1 AND 1000;
```

#### 2. 查询优化
```sql
-- 在远程端进行过滤
SELECT *
FROM quack_query('quack:localhost', 'SELECT id, name FROM users WHERE active = true AND created_date > ''2024-01-01''')
WHERE LENGTH(name) > 3;

-- 使用索引友好的查询
SELECT department, COUNT(*) as emp_count
FROM quack_query('quack:localhost', 'SELECT department FROM employees WHERE hire_date >= ''2024-01-01''')
GROUP BY department
HAVING COUNT(*) > 10;
```

**章节来源**
- [src/scan.rs:88-240](file://src/scan.rs#L88-L240)
- [src/uri.rs:20-125](file://src/uri.rs#L20-L125)

## 错误处理

### 错误类型分类

#### 1. URI 解析错误
- **错误**: `Invalid DuckDB Quack RPC URI, needs to start with 'quack:'`
- **原因**: URI 格式不正确
- **解决方案**: 确保 URI 以 `quack:` 开头

- **错误**: `Missing hostname`
- **原因**: 未指定主机名
- **解决方案**: 提供完整的主机名或 IP 地址

- **错误**: `Invalid Port`
- **原因**: 端口号无效
- **解决方案**: 使用 1-65535 之间的有效端口号

#### 2. 认证错误
- **错误**: `No authentication token found. Append ?token=xxx to the URI or create a secret: CREATE SECRET (TYPE quack, TOKEN 'xxx')`
- **原因**: 未提供认证 token
- **解决方案**: 
  - 在 URI 中添加 `?token=your_token`
  - 或者使用 DuckDB Secret 机制

#### 3. 连接错误
- **错误**: `Failed to connect to server: ...`
- **原因**: HTTP 连接失败
- **解决方案**: 检查网络连接、防火墙设置和服务器状态

#### 4. 查询错误
- **错误**: `PREPARE failed: ...`
- **原因**: SQL 查询解析失败
- **解决方案**: 检查 SQL 语法和权限

### 错误处理最佳实践

```mermaid
flowchart TD
Start([开始执行]) --> ParseURI["解析 URI 参数"]
ParseURI --> URICheck{"URI 格式正确?"}
URICheck --> |否| URIFail["返回 URI 解析错误"]
URICheck --> |是| ParseToken["提取 token"]
ParseToken --> TokenCheck{"token 存在?"}
TokenCheck --> |否| TokenFail["返回认证错误"]
TokenCheck --> |是| Connect["建立连接"]
Connect --> ConnCheck{"连接成功?"}
ConnCheck --> |否| ConnFail["返回连接错误"]
ConnCheck --> |是| Prepare["发送 PREPARE 请求"]
Prepare --> PrepCheck{"查询准备成功?"}
PrepCheck --> |否| PrepFail["返回查询错误"]
PrepCheck --> |是| Stream["开始流式传输数据"]
Stream --> Success["返回查询结果"]
URIFail --> End([结束])
TokenFail --> End
ConnFail --> End
PrepFail --> End
Success --> End
```

**图表来源**
- [src/scan.rs:88-138](file://src/scan.rs#L88-L138)

**章节来源**
- [src/scan.rs:88-138](file://src/scan.rs#L88-L138)
- [src/uri.rs:20-125](file://src/uri.rs#L20-L125)

## 性能优化

### 连接优化

#### 1. 连接池管理
- **最大缓存连接数**: 1 个（避免过多并发连接）
- **连接复用**: 自动复用已建立的连接
- **连接超时**: 建议设置合理的超时时间

#### 2. 查询优化策略
- **结果集大小控制**: 使用 `LIMIT` 限制返回行数
- **列选择**: 只查询需要的列，避免 `SELECT *`
- **过滤条件**: 在 SQL 中尽早应用过滤条件

### 内存优化

#### 1. 流式处理
- **批量大小**: 默认使用 DuckDB 的 DataChunk 机制
- **内存管理**: 自动释放不再使用的数据
- **垃圾回收**: 依赖 Rust 的 ARC 和智能指针

#### 2. 缓冲区管理
- **初始批次**: 服务器返回的初始数据批次
- **待处理队列**: 本地缓存的后续数据批次
- **队列大小**: 动态调整以平衡内存使用和性能

### 网络优化

#### 1. HTTP 连接优化
- **Keep-Alive**: 复用 HTTP 连接
- **压缩**: 支持 GZIP 压缩（取决于服务器配置）
- **超时设置**: 合理设置连接和读取超时

#### 2. 数据传输优化
- **二进制协议**: 使用紧凑的二进制格式
- **批量传输**: 服务器端批量发送数据
- **类型信息**: 仅传输必要的类型元数据

**章节来源**
- [src/client.rs:61-115](file://src/client.rs#L61-L115)
- [src/scan.rs:148-232](file://src/scan.rs#L148-L232)

## 内存管理

### Rust 内存模型

#### 1. 所有权系统
- **QuackClientConnection**: 使用 `Arc` 线程安全共享
- **QuackClient**: 短生命周期对象，自动回收
- **DataChunk**: 包含列向量的结构化数据

#### 2. 生命周期管理
- **连接生命周期**: 与 QuackClientConnection 绑定
- **数据生命周期**: 与 DataChunk 绑定
- **类型信息**: 与列定义绑定

### DuckDB 集成

#### 1. DataChunkHandle
- **自动内存管理**: DuckDB 负责分配和释放
- **向量化操作**: 高效的批量数据处理
- **零拷贝**: 尽可能减少数据复制

#### 2. FlatVector
- **扁平化存储**: 每列的连续内存布局
- **类型特定操作**: 针对不同数据类型的优化
- **null 值处理**: 高效的 null 值标记

### 内存使用监控

```mermaid
graph TB
subgraph "Rust 层"
A[QuackClientConnection<br/>Arc 共享]
B[QuackClient<br/>短生命周期]
C[DataChunk<br/>列向量]
D[VecDeque<br/>待处理队列]
end
subgraph "DuckDB 层"
E[DataChunkHandle<br/>自动管理]
F[FlatVector<br/>扁平存储]
G[LogicalTypeHandle<br/>类型信息]
end
A --> B
B --> C
C --> D
D --> E
E --> F
F --> G
```

**图表来源**
- [src/scan.rs:52-78](file://src/scan.rs#L52-L78)
- [src/scan.rs:244-270](file://src/scan.rs#L244-L270)

**章节来源**
- [src/scan.rs:52-78](file://src/scan.rs#L52-L78)
- [src/scan.rs:244-270](file://src/scan.rs#L244-L270)

## 常见场景和最佳实践

### 最佳实践

#### 1. 安全实践
- **使用 HTTPS**: 对于远程连接，确保使用 SSL
- **Token 管理**: 使用强随机 token，定期轮换
- **最小权限**: 为不同环境使用不同的 token
- **网络隔离**: 将数据库服务器放在受保护的网络环境中

#### 2. 性能实践
- **连接复用**: 复用连接而不是频繁建立新连接
- **批量处理**: 使用较大的数据批次减少网络往返
- **查询优化**: 在远程端进行数据过滤和聚合
- **索引利用**: 确保远程数据库上有适当的索引

#### 3. 可靠性实践
- **重试机制**: 实现指数退避的重试策略
- **超时设置**: 为网络操作设置合理的超时
- **监控告警**: 监控连接状态和查询性能
- **备份恢复**: 定期备份远程数据库

### 常见使用场景

#### 1. 数据仓库集成
```sql
-- 从多个数据源查询
SELECT 
    d.department_name,
    COUNT(e.id) as employee_count,
    AVG(e.salary) as avg_salary,
    MAX(e.hire_date) as latest_hire
FROM quack_query('quack:hr-db:9494', 'SELECT id, name, salary, hire_date FROM employees') e
JOIN quack_query('quack:dept-db:9494', 'SELECT id, name FROM departments') d ON e.department_id = d.id
GROUP BY d.id, d.department_name;
```

#### 2. 实时数据分析
```sql
-- 实时监控查询
SELECT 
    ts,
    COUNT(*) as event_count,
    AVG(latency_ms) as avg_latency
FROM quack_query('quack:analytics-db:9494', 'SELECT ts, latency_ms FROM performance_metrics WHERE ts >= NOW() - INTERVAL 1 HOUR')
GROUP BY ts
ORDER BY ts;
```

#### 3. 跨区域数据同步
```sql
-- 同步不同地区的数据
INSERT INTO local_events
SELECT 
    id,
    event_type,
    region,
    created_at,
    data
FROM quack_query('quack:eu-cluster:9494', 'SELECT id, event_type, region, created_at, data FROM events WHERE created_at >= ?')
WHERE region = 'EU';
```

### 连接超时处理

#### 1. 超时配置
- **连接超时**: 建议 5-30 秒
- **读取超时**: 建议 30-120 秒
- **查询超时**: 根据查询复杂度设置

#### 2. 重试机制
```mermaid
flowchart TD
Start([开始请求]) --> Attempt1["第一次尝试"]
Attempt1 --> Success1{"成功?"}
Success1 --> |是| Complete([完成])
Success1 --> |否| Retry1["等待 1 秒后重试"]
Retry1 --> Attempt2["第二次尝试"]
Attempt2 --> Success2{"成功?"}
Success2 --> |是| Complete
Success2 --> |否| Retry2["等待 2 秒后重试"]
Retry2 --> Attempt3["第三次尝试"]
Attempt3 --> Success3{"成功?"}
Success3 --> |是| Complete
Success3 --> |否| Fail([失败])
Complete --> End([结束])
Fail --> End
```

**图表来源**
- [src/client.rs:22-58](file://src/client.rs#L22-L58)

**章节来源**
- [src/client.rs:22-58](file://src/client.rs#L22-L58)
- [src/scan.rs:148-232](file://src/scan.rs#L148-L232)

## 架构概览

### 系统架构

```mermaid
graph TB
subgraph "客户端层"
DuckDB[DuckDB 引擎]
VTab[QuackQueryVTab]
Scan[扫描函数]
end
subgraph "网络层"
HTTP[HTTP 客户端]
URI[URI 解析器]
Message[消息协议]
end
subgraph "服务器层"
Server[Quack 服务器]
DB[远程 DuckDB]
Pool[连接池]
end
subgraph "存储层"
Storage[持久化存储]
Cache[缓存层]
end
DuckDB --> VTab
VTab --> Scan
Scan --> HTTP
HTTP --> URI
HTTP --> Message
Message --> Server
Server --> DB
DB --> Pool
Pool --> Storage
Cache --> Storage
subgraph "扩展接口"
CppExt[C++ 扩展]
RustExt[Rust 扩展]
end
CppExt --> DuckDB
RustExt --> DuckDB
```

**图表来源**
- [src/lib.rs:354-355](file://src/lib.rs#L354-L355)
- [src/scan.rs:82-86](file://src/scan.rs#L82-L86)

### 组件关系

#### 1. 主要组件
- **QuackQueryVTab**: DuckDB 表函数实现
- **QuackClientConnection**: HTTP 客户端连接管理
- **QuackUri**: URI 解析和验证
- **QuackMessage**: 二进制消息协议
- **DataChunk**: 数据传输载体

#### 2. 依赖关系
- QuackQueryVTab 依赖 QuackClientConnection
- QuackClientConnection 依赖 QuackUri
- QuackClientConnection 依赖 QuackMessage
- QuackMessage 依赖 DataChunk

**章节来源**
- [src/lib.rs:354-355](file://src/lib.rs#L354-L355)
- [src/scan.rs:82-86](file://src/scan.rs#L82-L86)
- [src/client.rs:63-115](file://src/client.rs#L63-L115)

## 故障排除指南

### 常见问题诊断

#### 1. 连接问题
**症状**: `Failed to connect to server: ...`
**诊断步骤**:
1. 检查 URI 格式是否正确
2. 验证网络连通性
3. 确认服务器端口开放
4. 检查防火墙设置

**解决方法**:
```sql
-- 使用正确的 URI 格式
SELECT * FROM quack_query('quack:localhost:9494', 'SELECT 1');

-- 检查服务器状态
SELECT * FROM quack_server_list();
```

#### 2. 认证问题
**症状**: `No authentication token found...`
**诊断步骤**:
1. 检查 URI 中是否包含 token 参数
2. 验证 token 是否正确
3. 检查服务器端 token 配置

**解决方法**:
```sql
-- 添加 token 参数
SELECT * FROM quack_query('quack:localhost:9494?token=your_token', 'SELECT 1');

-- 或使用 DuckDB Secret
CREATE SECRET (TYPE quack, TOKEN 'your_token');
SELECT * FROM quack_query('quack:localhost:9494', 'SELECT 1');
```

#### 3. 查询问题
**症状**: `PREPARE failed: ...`
**诊断步骤**:
1. 检查 SQL 语法
2. 验证表存在性和权限
3. 确认远程数据库状态

**解决方法**:
```sql
-- 简化查询进行测试
SELECT 1 FROM quack_query('quack:localhost', 'SELECT 1');

-- 检查表结构
SELECT * FROM quack_query('quack:localhost', 'DESCRIBE your_table');
```

### 性能问题诊断

#### 1. 查询缓慢
**症状**: 查询响应时间过长
**诊断方法**:
1. 使用 `EXPLAIN` 分析查询计划
2. 检查远程数据库索引
3. 监控网络延迟

**优化建议**:
```sql
-- 添加适当的索引
CREATE INDEX idx_your_column ON your_table(column_name);

-- 优化查询条件
SELECT * FROM quack_query('quack:localhost', 'SELECT * FROM your_table WHERE indexed_column = ?');
```

#### 2. 内存使用过高
**症状**: 内存占用持续增长
**诊断方法**:
1. 检查结果集大小
2. 监控 DataChunk 处理
3. 分析查询复杂度

**优化建议**:
```sql
-- 控制结果集大小
SELECT * FROM quack_query('quack:localhost', 'SELECT * FROM large_table LIMIT 1000');

-- 使用分页查询
WITH paginated AS (
    SELECT *, ROW_NUMBER() OVER (ORDER BY id) as rn
    FROM quack_query('quack:localhost', 'SELECT id, data FROM big_table')
)
SELECT * FROM paginated WHERE rn BETWEEN 1 AND 1000;
```

### 日志和监控

#### 1. 启用调试日志
```sql
-- 设置日志级别
SET global log_level = 'DEBUG';

-- 查看扩展加载日志
SELECT * FROM duckdb_extensions();
```

#### 2. 性能监控
```sql
-- 监控查询执行时间
EXPLAIN ANALYZE 
SELECT * FROM quack_query('quack:localhost', 'YOUR_QUERY');

-- 监控连接状态
SELECT * FROM quack_server_list();
```

**章节来源**
- [src/scan.rs:88-138](file://src/scan.rs#L88-L138)
- [src/client.rs:134-151](file://src/client.rs#L134-L151)

## 结论

`quack_query()` 函数为 DuckDB 提供了强大的远程查询能力，通过 HTTP 协议实现了跨进程、跨机器的数据访问。该函数具有以下特点：

### 核心优势
- **简单易用**: 直观的 SQL 语法，无需复杂的配置
- **高性能**: 流式数据传输和批量处理优化
- **安全可靠**: 完整的认证机制和错误处理
- **类型安全**: 完整的数据类型映射和验证

### 技术特色
- **二进制协议**: 高效的二进制消息传输
- **连接池管理**: 智能的连接复用和生命周期管理
- **内存优化**: Rust 的所有权模型确保内存安全
- **DuckDB 集成**: 深度集成 DuckDB 的向量化执行引擎

### 应用价值
- **数据仓库**: 实现多数据源的统一查询
- **实时分析**: 支持跨区域的实时数据访问
- **微服务架构**: 便于构建分布式数据查询系统
- **混合云**: 支持本地和云端数据的统一访问

通过合理使用 `quack_query()` 函数，开发者可以轻松构建高效、可靠的分布式数据查询应用，充分利用 DuckDB 的强大功能和 Quack 扩展的远程访问能力。