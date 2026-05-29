//===----------------------------------------------------------------------===//
// quack_ffi.hpp
//
// FFI declarations for Rust <-> C++ bridge
// All types in global namespace to avoid duckdb namespace conflicts
//===----------------------------------------------------------------------===//
#pragma once

#include <cstdint>

// Opaque handle for catalog info returned by Rust
struct QuackFFICatalog;

// Opaque handle for scan result returned by Rust
struct QuackScanResult;

extern "C" {

// Rust FFI: fetch catalog metadata from remote DuckDB
QuackFFICatalog* quack_ffi_get_catalog(const char *uri);

// Rust FFI: free catalog info
void quack_ffi_free_catalog(QuackFFICatalog* catalog);

// Rust FFI: get schema count
int32_t quack_ffi_catalog_schema_count(QuackFFICatalog* catalog);

// Rust FFI: get schema name
const char* quack_ffi_catalog_schema_name(QuackFFICatalog* catalog, int32_t schema_idx);

// Rust FFI: get table count for a schema
int32_t quack_ffi_catalog_table_count(QuackFFICatalog* catalog, int32_t schema_idx);

// Rust FFI: get table name
const char* quack_ffi_catalog_table_name(QuackFFICatalog* catalog, int32_t schema_idx, int32_t table_idx);

// Rust FFI: get column count for a table
int32_t quack_ffi_catalog_col_count(QuackFFICatalog* catalog, int32_t schema_idx, int32_t table_idx);

// Rust FFI: get column name
const char* quack_ffi_catalog_col_name(QuackFFICatalog* catalog, int32_t schema_idx, int32_t table_idx, int32_t col_idx);

// Rust FFI: get column type string
const char* quack_ffi_catalog_col_type(QuackFFICatalog* catalog, int32_t schema_idx, int32_t table_idx, int32_t col_idx);

// ── Scan FFI ──────────────────────────────────────────────────────────────

// Start a scan: connects to remote DuckDB, executes SQL, returns result handle
// Returns NULL on failure
QuackScanResult* quack_ffi_scan_start(const char *uri, const char *sql);

// Get column count from scan result
int32_t quack_ffi_scan_col_count(QuackScanResult *result);

// Get column name from scan result
const char* quack_ffi_scan_col_name(QuackScanResult *result, int32_t col_idx);

// Get column type string from scan result
const char* quack_ffi_scan_col_type(QuackScanResult *result, int32_t col_idx);

// Fetch next chunk of rows. Returns number of rows in this chunk, 0 if done.
// Values are returned as strings via out_values array: out_values[row * col_count + col]
// Caller must allocate out_values with max_rows * col_count entries.
// out_ownerships: for each cell, 1 if the string pointer is owned by Rust (caller must not free),
//                 0 if it's a static/temp string.
int32_t quack_ffi_scan_fetch(QuackScanResult *result, int32_t max_rows,
                              char **out_values, int32_t *out_ownerships);

// Free scan result
void quack_ffi_scan_free(QuackScanResult *result);

// C++ entry point: register StorageExtension with DuckDB DBConfig
int32_t quack_cpp_register_storage_ext(void *config_ptr, const char *ext_name);

} // extern "C"
