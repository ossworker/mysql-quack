---
name: code-review
description: Review code changes for the mysql-quack project (DuckDB Rust extension + C++ StorageExtension + Spring Boot server). Checks protocol compatibility, FFI safety, memory management, SQL injection prevention, and DuckDB extension best practices. Use when reviewing pull requests, examining code diffs, or when the user asks for a code review in this project.
---

# mysql-quack Code Review

## Project Context

mysql-quack is a DuckDB loadable extension written in Rust with a C++ shim, plus a Spring Boot Java server. It implements a custom binary protocol (Quack Protocol) over HTTP to let DuckDB clients `ATTACH` to remote DuckDB/MySQL databases.

## Review Checklist

### Rust Extension (`src/`)

- [ ] **VTab Safety**: `#[repr(C)]` struct fields match DuckDB's expected layout exactly
- [ ] **FFI Boundary**: `unsafe` blocks are minimized and documented with `# Safety` comments
- [ ] **Connection Pool**: `CONN_POOL` uses `duckdb_connection` raw pointers correctly; connections are returned after use
- [ ] **Message Encoding**: Little-endian byte order is preserved; `LogicalTypeId` values match between Rust and Java
- [ ] **Null Handling**: `Value::Null` is correctly serialized with `is_valid = 0` flag
- [ ] **URI Parsing**: Token extraction from query string is robust against malformed URIs
- [ ] **Error Propagation**: `Err(String)` messages are user-friendly, not internal panics

### C++ StorageExtension (`cpp/src/`)

- [ ] **Symbol Resolution**: C++ code relies on DuckDB internal symbols resolved at load time via `-undefined,dynamic_lookup`
- [ ] **Memory Ownership**: FFI pointers from Rust are properly freed by C++ (`quack_ffi_free_catalog`)
- [ ] **Attach Path**: `info.path` handling matches DuckDB's prefix stripping behavior (`quack:` vs no prefix)
- [ ] **Type Mapping**: `TransformStringToLogicalTypeId()` covers all types the server can return

### Java Server (`spring-boot-server/`)

- [ ] **SQL Injection**: All user-provided SQL goes through parameterized queries; `schema`/`table` names are escaped (`\"` → `\"\"`)
- [ ] **Session Management**: `QuackSession` connections are closed on removal; `lastActivity` is updated
- [ ] **Connection Sharing**: DuckDB backend uses `DuckDBConnection.duplicate()`; MySQL backend creates independent connections
- [ ] **Catalog Rewrite**: MySQL backend correctly rewrites `duckdb_tables()`, `duckdb_views()`, `ORDER BY ALL`
- [ ] **Protocol Encoding**: `QuackMessageEncoder` writes little-endian; `FetchResponse` includes `colTypes`
- [ ] **Resource Cleanup**: `ResultSet` and `Statement` are closed in try-with-resources

### Protocol Compatibility

- [ ] **Message Type IDs**: Rust (`message.rs`) and Java (`MessageType.java`) enums stay synchronized
- [ ] **Value Serialization**: `serialize_value` / `deserialize_value` logic is mirror images across Rust and Java
- [ ] **UUID Format**: `result_uuid` uses `(i64 high, u64 low)` hugeint layout consistently
- [ ] **Chunk Pagination**: `needs_more_fetch` + `FetchRequest` loop works for both small and large result sets

## Severity Levels

- **Critical**: Security vulnerability, data corruption risk, crash, protocol break
- **Major**: Logic bug, memory leak, resource leak, API incompatibility
- **Minor**: Style issue, missing doc, suboptimal pattern
- **Suggestion**: Refactoring idea, performance hint

## Common Issues to Flag

### 1. Import Conflicts

`import com.quack.server.quack.protocol.*` wildcard import conflicts with `org.springframework.beans.factory.annotation.Value`. Use explicit imports for `protocol` classes.

### 2. `@Value` Annotation

Never mix `import com.quack.server.quack.protocol.*` with Spring's `@Value`. Either:
- Remove wildcard import, use explicit imports
- Or use fully qualified `@org.springframework.beans.factory.annotation.Value`

### 3. DuckDB `:memory:` Isolation

Each `DriverManager.getConnection("jdbc:duckdb::memory:")` creates a **new empty database**. To share data across sessions, use `DuckDBConnection.duplicate()` from a shared parent connection.

### 4. DDL via `quack_query`

`quack_query()` requires at least one output column. DDL statements (CREATE, INSERT) should not be sent through `quack_query`; use REST API `/api/v1/execute` or server-side initialization instead.

### 5. `ORDER BY ALL` (DuckDB-specific)

This syntax does not exist in MySQL. The server must strip it when `database.backend=mysql`.

### 6. Unsigned Extension Loading

The extension is unsigned. Users must start DuckDB with `-unsigned` or set `allow_unsigned_extensions=true`.

## Review Output Format

```markdown
## Summary
[1-2 sentence overview of the change]

## Critical
- [ ] [Issue description with file:line reference]

## Major
- [ ] [Issue description with file:line reference]

## Minor
- [ ] [Issue description]

## Suggestions
- [ ] [Improvement idea]

## Approved?
[ ] Yes / [ ] Conditionally / [ ] No
```
