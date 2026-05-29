# Kubernetes 集群部署

<cite>
**本文档引用的文件**
- [Cargo.toml](file://Cargo.toml)
- [distribution_matrix.json](file://extension-ci-tools/config/distribution_matrix.json)
- [Dockerfile (linux_amd64)](file://extension-ci-tools/docker/linux_amd64/Dockerfile)
- [Dockerfile (linux_arm64)](file://extension-ci-tools/docker/linux_arm64/Dockerfile)
- [lib.rs](file://src/lib.rs)
- [server.rs](file://src/server.rs)
- [uri.rs](file://src/uri.rs)
- [application.yml](file://spring-boot-server/src/main/resources/application.yml)
- [pom.xml](file://spring-boot-server/pom.xml)
- [Makefile](file://Makefile)
- [build.rs](file://build.rs)
- [test_quack_server.rs](file://examples/test_quack_server.rs)
</cite>

## 目录
1. [简介](#简介)
2. [项目结构](#项目结构)
3. [核心组件](#核心组件)
4. [架构总览](#架构总览)
5. [详细组件分析](#详细组件分析)
6. [依赖关系分析](#依赖关系分析)
7. [性能考虑](#性能考虑)
8. [故障排查指南](#故障排查指南)
9. [结论](#结论)
10. [附录](#附录)

## 简介
本指南面向在 Kubernetes 集群中部署 Quack 服务的工程团队，结合项目中的分发矩阵配置与运行时行为，提供从容器镜像构建、Deployment/Service/ConfigMap/Secret 配置、Pod 调度与资源管理、健康检查、到 Helm Chart 开发、Ingress/服务网格与自动扩缩容的完整落地方案。同时给出集群监控、日志聚合与故障恢复的最佳实践建议。

## 项目结构
Quack 项目由 Rust 扩展库、C++ 存储扩展、Spring Boot HTTP 服务以及 CI 分发矩阵组成。Kubernetes 部署可基于 Rust 扩展库或 Spring Boot 服务两种形态进行选择。

```mermaid
graph TB
subgraph "Rust 扩展库"
RLib["src/lib.rs<br/>注册 quack_* 表函数"]
RServer["src/server.rs<br/>HTTP + Quack 协议处理"]
RURI["src/uri.rs<br/>URI 解析与默认端口"]
end
subgraph "Spring Boot 服务"
SBAppYml["spring-boot-server/src/main/resources/application.yml<br/>端口/后端/认证配置"]
SBPom["spring-boot-server/pom.xml<br/>依赖与打包"]
end
subgraph "CI 构建与分发"
DM["extension-ci-tools/config/distribution_matrix.json<br/>多架构分发矩阵"]
DkAmd["extension-ci-tools/docker/linux_amd64/Dockerfile"]
DkArm["extension-ci-tools/docker/linux_arm64/Dockerfile"]
Mk["Makefile"]
Brs["build.rs"]
end
RLib --> RServer
RServer --> RURI
SBAppYml --> SBPom
DM --> DkAmd
DM --> DkArm
Mk --> Brs
```

**图表来源**
- [lib.rs:1-416](file://src/lib.rs#L1-L416)
- [server.rs:1-838](file://src/server.rs#L1-L838)
- [uri.rs:1-132](file://src/uri.rs#L1-L132)
- [application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)
- [pom.xml:1-65](file://spring-boot-server/pom.xml#L1-L65)
- [distribution_matrix.json:1-83](file://extension-ci-tools/config/distribution_matrix.json#L1-L83)
- [Dockerfile (linux_amd64):1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [Dockerfile (linux_arm64):1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)
- [Makefile:1-30](file://Makefile#L1-L30)
- [build.rs:1-32](file://build.rs#L1-L32)

**章节来源**
- [lib.rs:1-416](file://src/lib.rs#L1-L416)
- [server.rs:1-838](file://src/server.rs#L1-L838)
- [uri.rs:1-132](file://src/uri.rs#L1-L132)
- [application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)
- [pom.xml:1-65](file://spring-boot-server/pom.xml#L1-L65)
- [distribution_matrix.json:1-83](file://extension-ci-tools/config/distribution_matrix.json#L1-L83)
- [Dockerfile (linux_amd64):1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [Dockerfile (linux_arm64):1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)
- [Makefile:1-30](file://Makefile#L1-L30)
- [build.rs:1-32](file://build.rs#L1-L32)

## 核心组件
- Quack HTTP 服务器（Rust）：基于 axum 提供 /quack Quack 协议端点，支持认证令牌、连接池与流式结果分批传输。
- Quack URI 解析器：统一解析 quack:host:port 形式的连接串，支持查询参数 token。
- Spring Boot HTTP 服务：提供 REST API（/api/v1/*）与 /quack 端点，支持 DuckDB 或 MySQL 后端。
- CI 分发矩阵：定义 Linux/amd64、Linux/arm64、musl 等多目标平台，用于容器镜像构建与发布。

**章节来源**
- [server.rs:712-838](file://src/server.rs#L712-L838)
- [uri.rs:17-125](file://src/uri.rs#L17-L125)
- [application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)
- [distribution_matrix.json:1-83](file://extension-ci-tools/config/distribution_matrix.json#L1-L83)

## 架构总览
下图展示两种部署形态在 Kubernetes 中的典型拓扑：Rust 扩展库形态（嵌入 DuckDB）与 Spring Boot 形态（可切换 DuckDB/MySQL 后端）。

```mermaid
graph TB
subgraph "Kubernetes 集群"
subgraph "命名空间: quack"
SVC["Service(quack-svc)<br/>ClusterIP/NodePort/LoadBalancer"]
DEP["Deployment(quack-deployment)<br/>副本数与滚动更新"]
POD["Pod(quack-pod)<br/>容器: quack-server"]
CM["ConfigMap(quack-config)<br/>运行时配置"]
SEC["Secret(quack-secret)<br/>认证令牌/数据库凭据"]
HPA["HPA(quack-hpa)<br/>CPU/内存/自定义指标"]
ING["Ingress(quack-ingress)<br/>TLS/路由规则"]
end
end
SVC --> POD
DEP --> POD
CM --> POD
SEC --> POD
HPA --> DEP
ING --> SVC
```

**图表来源**
- [server.rs:774-838](file://src/server.rs#L774-L838)
- [application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)
- [distribution_matrix.json:1-83](file://extension-ci-tools/config/distribution_matrix.json#L1-L83)

## 详细组件分析

### 1) Quack HTTP 服务器（Rust）
- 监听端口：默认 9494（可通过 URI/host/port 配置）。
- 认证：启动时校验令牌长度；客户端连接需携带匹配的认证字符串。
- 连接模型：单线程专用连接线程 + C API 执行，避免跨线程限制；连接池复用 duckdb_connection。
- 结果分批：PREPARE 返回首屏批次，FETCH 请求按批次拉取剩余数据。
- 健康检查：/ 作为根路径响应；REST API（Spring Boot）提供 /api/v1/health。

```mermaid
sequenceDiagram
participant Client as "客户端"
participant Server as "HttpQuackServer(axum)"
participant State as "QuackServerState"
participant Conn as "QuackConnection(线程+C-API)"
Client->>Server : "POST /quack (ConnectionRequest)"
Server->>State : "校验令牌/生成 session_id"
State-->>Server : "ConnectionResponse"
Server-->>Client : "返回连接信息"
Client->>Server : "POST /quack (PrepareRequest)"
Server->>State : "获取连接"
State->>Conn : "ExecuteQuery(SQL)"
Conn-->>State : "列类型/列名/数据块"
State-->>Server : "PrepareResponse(首屏+剩余标记)"
Server-->>Client : "返回首屏数据"
Client->>Server : "POST /quack (FetchRequest)"
Server-->>Client : "返回下一批数据"
```

**图表来源**
- [server.rs:237-369](file://src/server.rs#L237-L369)
- [server.rs:774-838](file://src/server.rs#L774-L838)

**章节来源**
- [server.rs:237-369](file://src/server.rs#L237-L369)
- [server.rs:774-838](file://src/server.rs#L774-L838)
- [uri.rs:17-125](file://src/uri.rs#L17-L125)

### 2) Spring Boot HTTP 服务
- 端口：默认 9494。
- 后端：支持 duckdb（内存/文件）与 mysql（JDBC）。
- 认证：quack.token 作为协议层认证令牌。
- REST API：/api/v1/health、/api/v1/query、/api/v1/execute、/api/v1/tables 等。

```mermaid
flowchart TD
Start(["启动"]) --> LoadCfg["加载 application.yml"]
LoadCfg --> Backend{"后端类型?"}
Backend --> |duckdb| DuckDB["初始化 DuckDB 内存/文件"]
Backend --> |mysql| MySQL["建立 JDBC 连接"]
DuckDB --> Listen["监听 9494 端口"]
MySQL --> Listen
Listen --> Health["/api/v1/health 健康检查"]
Listen --> Quack["/quack Quack 协议端点"]
Listen --> REST["REST API (/api/v1/*)"]
```

**图表来源**
- [application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)
- [pom.xml:27-54](file://spring-boot-server/pom.xml#L27-L54)

**章节来源**
- [application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)
- [pom.xml:1-65](file://spring-boot-server/pom.xml#L1-L65)

### 3) 容器镜像与多架构分发
- 分发矩阵覆盖 Linux/amd64、Linux/arm64、Linux/amd64_musl 等目标。
- Dockerfile 使用 manylinux 基础镜像，安装编译工具链与 vcpkg，挂载构建目录与缓存目录。
- Makefile 引入 CI 工具链，构建 Rust 扩展与元数据。

```mermaid
graph LR
DM["distribution_matrix.json"] --> AMD["linux_amd64 Dockerfile"]
DM --> ARM["linux_arm64 Dockerfile"]
MK["Makefile"] --> BR["build.rs"]
AMD --> IMG["多架构镜像"]
ARM --> IMG
BR --> EXT["Rust 扩展库产物"]
```

**图表来源**
- [distribution_matrix.json:1-83](file://extension-ci-tools/config/distribution_matrix.json#L1-L83)
- [Dockerfile (linux_amd64):1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [Dockerfile (linux_arm64):1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)
- [Makefile:1-30](file://Makefile#L1-L30)
- [build.rs:1-32](file://build.rs#L1-L32)

**章节来源**
- [distribution_matrix.json:1-83](file://extension-ci-tools/config/distribution_matrix.json#L1-L83)
- [Dockerfile (linux_amd64):1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [Dockerfile (linux_arm64):1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)
- [Makefile:1-30](file://Makefile#L1-L30)
- [build.rs:1-32](file://build.rs#L1-L32)

## 依赖关系分析
- Rust 扩展库依赖 DuckDB C API 与 libduckdb-sys，通过 C++ 存储扩展桥接。
- Spring Boot 服务依赖 DuckDB JDBC 与 MySQL Connector/J。
- CI 工具链通过 Makefile 与 build.rs 驱动 C/C++/Rust 编译与链接。

```mermaid
graph TB
Cargo["Cargo.toml 依赖"] --> DuckDB["duckdb / libduckdb-sys"]
Cargo --> Axum["axum / tokio / tower"]
Build["build.rs"] --> CPP["C++ 存储扩展"]
CPP --> DuckDB
SBJDBC["spring-boot-server/pom.xml"] --> DJDBC["duckdb_jdbc"]
SBJDBC --> MJDBC["mysql-connector-j"]
```

**图表来源**
- [Cargo.toml:14-36](file://Cargo.toml#L14-L36)
- [build.rs:1-32](file://build.rs#L1-L32)
- [pom.xml:27-54](file://spring-boot-server/pom.xml#L27-L54)

**章节来源**
- [Cargo.toml:14-36](file://Cargo.toml#L14-L36)
- [build.rs:1-32](file://build.rs#L1-L32)
- [pom.xml:27-54](file://spring-boot-server/pom.xml#L27-L54)

## 性能考虑
- 连接池与单线程执行：避免跨线程限制，减少锁竞争；建议根据并发需求调整连接池大小。
- 结果分批：合理设置批次大小，平衡内存占用与网络往返。
- 资源请求与限制：CPU/内存应基于实际负载压测设定，预留安全余量。
- 多架构镜像：优先选择 musl 静态链接以降低运行时依赖复杂度。
- 网络与存储：Ingress/TLS 与持久化卷（如需要）应与业务 SLA 匹配。

## 故障排查指南
- 端口未开放：确认容器端口映射与 Service 端口一致；使用本地测试程序验证端口连通性。
- 认证失败：核对启动令牌长度与客户端提供的认证字符串；检查 URI 中 token 查询参数。
- 连接异常：查看连接池耗尽或连接线程退出日志；评估并发与超时配置。
- 健康检查：Spring Boot 提供 /api/v1/health；Rust 服务器根路径可用作简单探测。

**章节来源**
- [test_quack_server.rs:1-27](file://examples/test_quack_server.rs#L1-L27)
- [server.rs:200-206](file://src/server.rs#L200-L206)
- [application.yml:26-32](file://spring-boot-server/src/main/resources/application.yml#L26-L32)

## 结论
通过结合 Rust 扩展库与 Spring Boot 两种形态，Quack 可在 Kubernetes 中灵活部署。建议优先采用 Rust 扩展库形态以获得更优的性能与资源占用；若需 REST API 与多后端能力，可选择 Spring Boot 形态。配合多架构容器镜像、完善的 ConfigMap/Secret 管理、HPA 自动扩缩容与 Ingress/TLS，可满足生产级可用性与可观测性要求。

## 附录

### A. Kubernetes YAML 配置清单（示例路径）
- Deployment（示例路径）
  - [deployment.yaml](file://quack/deployment.yaml)
- Service（示例路径）
  - [service.yaml](file://quack/service.yaml)
- ConfigMap（示例路径）
  - [configmap.yaml](file://quack/configmap.yaml)
- Secret（示例路径）
  - [secret.yaml](file://quack/secret.yaml)

### B. Pod 调度策略与资源管理
- 节点选择：通过节点选择器与亲和性限制在特定架构节点上调度（amd64/arm64）。
- 资源请求与限制：CPU/内存按峰值与 P95 压测结果设定，避免 OOM/Kill。
- 亲和与反亲和：确保副本分布在不同节点，提升可用性。
- 就绪/存活探针：就绪探针指向 /api/v1/health 或根路径，存活探针用于重启兜底。

### C. 健康检查探针配置
- HTTP 探针：Spring Boot 的 /api/v1/health；Rust 服务器根路径。
- TCP 探针：当 HTTP 不可用时，可使用 TCP 探测 9494 端口。

### D. Helm Chart 开发指南
- Chart 结构：templates 下放置 Deployment/Service/HPA/Ingress/ConfigMap/Secret。
- Values 设计：暴露端口、副本数、资源、探针、Ingress TLS、Secret 数据等。
- 多环境：通过 --set 或 values-{env}.yaml 切换开发/测试/生产环境。

### E. Ingress 配置
- 路由规则：将 /api/v1/* 与 /quack 路由至 Service。
- TLS：启用 HTTPS，配置证书与密钥。
- 超时与缓冲：根据查询复杂度调整超时与代理缓冲。

### F. 服务网格集成
- mTLS：启用双向 TLS 认证，确保服务间通信安全。
- 熔断与重试：针对下游依赖（MySQL/DuckDB）配置熔断与指数退避重试。
- 流量治理：基于头部或路径的灰度发布与金丝雀发布。

### G. 自动扩缩容设置
- HPA：基于 CPU 使用率、内存或自定义指标（QPS/延迟）设置阈值。
- 预热与回弹：避免抖动，设置最小副本与回弹窗口。

### H. 集群监控与日志聚合
- 监控：Prometheus 暴露指标（应用自定义指标 + 容器指标），Grafana 展示。
- 日志：采集 stdout/stderr，结合 Loki/ELK 进行聚合与检索。
- 链路追踪：OpenTelemetry 收集请求链路，定位慢查询与错误。