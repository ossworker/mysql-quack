# Docker 容器化部署

<cite>
**本文引用的文件**
- [Cargo.toml](file://Cargo.toml)
- [Makefile](file://Makefile)
- [extension-ci-tools/docker/linux_amd64/Dockerfile](file://extension-ci-tools/docker/linux_amd64/Dockerfile)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile)
- [extension-ci-tools/docker/linux_arm64/Dockerfile](file://extension-ci-tools/docker/linux_arm64/Dockerfile)
- [src/lib.rs](file://src/lib.rs)
- [src/server.rs](file://src/server.rs)
- [spring-boot-server/src/main/resources/application.yml](file://spring-boot-server/src/main/resources/application.yml)
- [OPEN_SPEC.md](file://OPEN_SPEC.md)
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
本指南面向希望将 Quack 扩展与 DuckDB 结合，以容器方式部署与运行的用户。基于仓库中的 Dockerfile 配置，系统性说明如何构建多架构（x86_64、musl、ARM64）容器镜像，解释构建参数、运行时要求、Docker Compose 示例、环境变量、卷挂载策略、网络配置、健康检查、日志收集与资源限制，并给出在不同环境中的部署与管理建议。

## 项目结构
Quack 项目由 Rust 扩展与 Spring Boot 服务两部分组成，Dockerfile 位于 extension-ci-tools/docker 下，分别针对 Linux 多架构与 musl 构建场景。Makefile 提供统一的构建入口，Cargo.toml 描述扩展的依赖与发布配置。

```mermaid
graph TB
subgraph "Docker 构建层"
X86["Dockerfile<br/>linux_amd64"]
MUSL["Dockerfile<br/>linux_amd64_musl"]
ARM["Dockerfile<br/>linux_arm64"]
end
subgraph "构建工具链"
MAKE["Makefile"]
CARGO["Cargo.toml"]
end
subgraph "应用层"
RUST_EXT["Rust 扩展<br/>src/lib.rs"]
AXUM_SRV["HTTP 服务器<br/>src/server.rs"]
SBOOT["Spring Boot 服务<br/>application.yml"]
end
X86 --> MAKE
MUSL --> MAKE
ARM --> MAKE
MAKE --> CARGO
CARGO --> RUST_EXT
RUST_EXT --> AXUM_SRV
SBOOT -. 另行部署 .-> AXUM_SRV
```

**图表来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile:1-94](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile#L1-L94)
- [extension-ci-tools/docker/linux_arm64/Dockerfile:1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)
- [Makefile:1-30](file://Makefile#L1-L30)
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [src/lib.rs:1-416](file://src/lib.rs#L1-L416)
- [src/server.rs:1-800](file://src/server.rs#L1-L800)
- [spring-boot-server/src/main/resources/application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)

**章节来源**
- [Makefile:1-30](file://Makefile#L1-L30)
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)

## 核心组件
- 多架构 Dockerfile：提供 x86_64、musl 与 ARM64 三种构建环境，均基于扩展 CI 工具链，确保与 DuckDB 版本匹配。
- 构建入口 Makefile：统一调用 CI 工具链中的 Rust Makefile，完成 Debug/Release 构建与测试目标。
- Rust 扩展与 HTTP 服务器：扩展入口注册多个表函数；内置 HTTP 服务器用于 Quack 协议通信。
- Spring Boot 服务：独立的 REST 服务，提供健康检查与查询接口，可与 Rust 扩展配合使用。

**章节来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile:1-94](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile#L1-L94)
- [extension-ci-tools/docker/linux_arm64/Dockerfile:1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)
- [Makefile:13-29](file://Makefile#L13-L29)
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)
- [src/server.rs:712-765](file://src/server.rs#L712-L765)
- [spring-boot-server/src/main/resources/application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)

## 架构总览
下图展示容器内构建与运行的整体流程：Dockerfile 定义构建环境，Makefile 触发 Cargo 构建，生成扩展库；运行时由 Rust 扩展启动 HTTP 服务器或与 Spring Boot 服务协同工作。

```mermaid
sequenceDiagram
participant Dev as "开发者"
participant Docker as "Docker 引擎"
participant Img as "构建镜像"
participant Ctn as "容器"
participant Ext as "Rust 扩展"
participant Srv as "HTTP 服务器"
Dev->>Docker : "docker build -f <Dockerfile>"
Docker->>Img : "准备基础镜像与工具链"
Img->>Ctn : "创建构建容器"
Ctn->>Ctn : "执行 Makefile -> Cargo 构建"
Ctn-->>Dev : "产出扩展二进制"
Dev->>Docker : "docker run quack : latest"
Docker->>Ctn : "启动容器"
Ctn->>Ext : "加载扩展"
Ext->>Srv : "启动 HTTP 服务器"
Srv-->>Dev : "对外提供服务"
```

**图表来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [Makefile:13-29](file://Makefile#L13-L29)
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)
- [src/server.rs:712-765](file://src/server.rs#L712-L765)

## 详细组件分析

### 多架构 Dockerfile 分析
- x86_64（manylinux_2_28）：安装编译工具、CMake、AWS CLI、ccache、Java/Maven、VCPKG，设置工作目录与卷，支持条件安装解析器工具与 Fortran、Go、Rust 等附加工具链。
- musl（Alpine）：精简基础镜像，安装 clang、cmake、ninja、aws-cli、ccache、VCPKG，设置平台变量与 FORCE_SYSTEM_BINARIES，便于静态链接。
- ARM64（manylinux_2_28_aarch64）：与 x86_64 类似，但使用 aarch64 的 CMake 与 AWS CLI 安装包。

```mermaid
flowchart TD
Start(["开始"]) --> Base["选择基础镜像"]
Base --> Tools["安装编译工具链与依赖"]
Tools --> VCPKG["初始化 VCPKG 并设置工具链路径"]
VCPKG --> Env["设置通用环境变量与工作目录"]
Env --> Extra{"是否需要附加工具链？"}
Extra --> |是| AddTools["安装解析器/Go/Rust/Fortran"]
Extra --> |否| Skip["跳过"]
AddTools --> Done(["完成"])
Skip --> Done
```

**图表来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile:1-94](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile#L1-L94)
- [extension-ci-tools/docker/linux_arm64/Dockerfile:1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)

**章节来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile:1-94](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile#L1-L94)
- [extension-ci-tools/docker/linux_arm64/Dockerfile:1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)

### 构建参数与环境变量
- 构建参数（ARG）：vcpkg_url、vcpkg_commit、extra_toolchains，用于指定 VCPKG 源与可选工具链安装。
- 环境变量（ENV）：GEN=ninja、DUCKDB_PLATFORM（musl 场景）、VCPKG_ROOT/VCPKG_TOOLCHAIN_PATH、CCACHE_*、PATH 等。
- 工作目录与卷：/duckdb_build_dir（构建产物挂载）、/ccache_dir（缓存卷）。

**章节来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:27-57](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L27-L57)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile:13-44](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile#L13-L44)
- [extension-ci-tools/docker/linux_arm64/Dockerfile:29-59](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L29-L59)

### 运行时要求与服务暴露
- Rust 扩展内置 HTTP 服务器，监听主机与端口由 URI 决定；可通过 quack_serve 表函数启动并输出监听信息。
- Spring Boot 服务默认端口为 9494，提供健康检查与查询接口。

```mermaid
sequenceDiagram
participant DuckDB as "DuckDB 引擎"
participant Ext as "Rust 扩展"
participant Srv as "HTTP 服务器"
participant Client as "客户端"
DuckDB->>Ext : "调用扩展入口"
Ext->>Srv : "创建并启动 HTTP 服务器"
Srv-->>DuckDB : "返回监听地址与令牌"
Client->>Srv : "POST /quack 或 /api/v1/..."
Srv-->>Client : "响应结果"
```

**图表来源**
- [src/lib.rs:130-163](file://src/lib.rs#L130-L163)
- [src/server.rs:712-765](file://src/server.rs#L712-L765)
- [OPEN_SPEC.md:235-244](file://OPEN_SPEC.md#L235-L244)

**章节来源**
- [src/lib.rs:130-163](file://src/lib.rs#L130-L163)
- [src/server.rs:712-765](file://src/server.rs#L712-L765)
- [OPEN_SPEC.md:235-244](file://OPEN_SPEC.md#L235-L244)

### Docker Compose 配置示例
以下为概念性示例，展示如何组合 Rust 扩展与 Spring Boot 服务（请按实际需求调整镜像、端口映射、环境变量与卷）：

```mermaid
graph TB
subgraph "Compose 服务"
RustSvc["quack-rust:<tag>"]
BootSvc["quack-spring:<tag>"]
end
subgraph "网络"
Net["自定义网络"]
end
subgraph "存储"
Vol["命名卷: /duckdb_build_dir"]
LogVol["日志卷: /var/log/quack"]
end
RustSvc --> Net
BootSvc --> Net
RustSvc --- Vol
BootSvc --- LogVol
```

[本图为概念性示意，无需图表来源]

### 环境变量与配置
- Rust 扩展（quack_serve）：支持通过具名参数传入 uri 与 token；内部会校验 token 长度。
- Spring Boot：application.yml 提供 server.port、backend、duckdb.path、mysql.*、quack.* 等配置项。

**章节来源**
- [src/lib.rs:72-91](file://src/lib.rs#L72-L91)
- [spring-boot-server/src/main/resources/application.yml:1-33](file://spring-boot-server/src/main/resources/application.yml#L1-L33)

### 卷挂载策略
- 构建期：/duckdb_build_dir 作为构建产物挂载点；/ccache_dir 用于缓存编译结果。
- 运行期：根据业务需要挂载 DuckDB 数据库文件、日志目录与扩展二进制。

**章节来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:46-57](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L46-L57)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile:35-44](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile#L35-L44)
- [extension-ci-tools/docker/linux_arm64/Dockerfile:47-59](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L47-L59)

### 网络配置
- Rust 扩展：通过 quack_serve 输出监听地址与 HTTP URL，客户端通过该地址访问。
- Spring Boot：默认 9494 端口，需在 Compose 中进行端口映射或通过反向代理暴露。

**章节来源**
- [src/lib.rs:155-161](file://src/lib.rs#L155-L161)
- [spring-boot-server/src/main/resources/application.yml:1-2](file://spring-boot-server/src/main/resources/application.yml#L1-L2)

### 健康检查与日志收集
- 健康检查：Spring Boot 提供 /api/v1/health；Rust 扩展未内置 HTTP 健康端点，可结合外部探针或容器编排平台的就绪/存活探针。
- 日志收集：建议将容器标准输出接入集中式日志系统；如需持久化日志，挂载日志卷并在应用侧配置日志输出到 stdout/stderr。

**章节来源**
- [OPEN_SPEC.md:235-239](file://OPEN_SPEC.md#L235-L239)

### 资源限制设置
- CPU/内存限制：在 Compose 中通过 deploy.resources 或 Kubernetes 中通过 resource requests/limits 设置。
- 文件描述符与线程：根据并发连接数适当提高 ulimit。

[本节为通用实践建议，无需章节来源]

## 依赖关系分析
- 构建链路：Dockerfile -> Makefile -> Cargo -> Rust 扩展 -> HTTP 服务器。
- 运行链路：DuckDB 加载扩展 -> 启动 HTTP 服务器 -> 外部客户端访问。

```mermaid
graph LR
DF_X86["Dockerfile x86_64"] --> MK["Makefile"]
DF_MUSL["Dockerfile musl"] --> MK
DF_ARM["Dockerfile ARM64"] --> MK
MK --> CT["Cargo.toml"]
CT --> RS["Rust 扩展"]
RS --> SRV["HTTP 服务器"]
```

**图表来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:1-101](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L1-L101)
- [extension-ci-tools/docker/linux_amd64_musl/Dockerfile:1-94](file://extension-ci-tools/docker/linux_amd64_musl/Dockerfile#L1-L94)
- [extension-ci-tools/docker/linux_arm64/Dockerfile:1-103](file://extension-ci-tools/docker/linux_arm64/Dockerfile#L1-L103)
- [Makefile:13-29](file://Makefile#L13-L29)
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)
- [src/server.rs:712-765](file://src/server.rs#L712-L765)

**章节来源**
- [Makefile:13-29](file://Makefile#L13-L29)
- [Cargo.toml:1-36](file://Cargo.toml#L1-L36)
- [src/lib.rs:310-383](file://src/lib.rs#L310-L383)
- [src/server.rs:712-765](file://src/server.rs#L712-L765)

## 性能考虑
- 编译优化：启用 LTO 与符号剥离；合理设置 ccache 缓存大小与压缩级别。
- 运行优化：连接池复用 DuckDB 连接；批量传输减少网络往返；控制并发会话数量。

**章节来源**
- [Cargo.toml:10-12](file://Cargo.toml#L10-L12)
- [src/server.rs:57-84](file://src/server.rs#L57-L84)

## 故障排查指南
- 构建失败：检查 Dockerfile 中工具链版本与网络可达性；确认 vcpkg_url/commit 正确。
- 运行异常：查看容器日志；验证 token 长度与格式；确认端口未被占用。
- 连接问题：核对 quack_serve 输出的监听地址与防火墙规则；确认客户端与服务在同一网络或正确映射端口。

**章节来源**
- [extension-ci-tools/docker/linux_amd64/Dockerfile:27-57](file://extension-ci-tools/docker/linux_amd64/Dockerfile#L27-L57)
- [src/lib.rs:200-205](file://src/lib.rs#L200-L205)
- [src/server.rs:737-751](file://src/server.rs#L737-L751)

## 结论
通过仓库提供的多架构 Dockerfile 与 Makefile，可以稳定地构建 Quack 扩展的容器镜像。结合 Rust 扩展内置 HTTP 服务器与 Spring Boot 服务，可在容器环境中快速部署与运行。建议在生产中配合健康检查、日志收集与资源限制策略，确保服务的稳定性与可观测性。

## 附录
- Dockerfile 使用说明：参考 CI 工具仓库中的工作流与说明，按需传递 vcpkg_url、vcpkg_commit、extra_toolchains 等参数。
- 版本对应：确保构建镜像与目标 DuckDB 版本一致，避免 ABI 不兼容。

**章节来源**
- [extension-ci-tools/docker/README.md:1-5](file://extension-ci-tools/docker/README.md#L1-L5)