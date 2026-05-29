//===----------------------------------------------------------------------===//
// quack_register.cpp
//
// C++ entry point for registering StorageExtension
// Called from Rust via FFI
//===----------------------------------------------------------------------===//
#include "quack_storage_extension.hpp"
#include "quack_ffi.hpp"

#include "duckdb/main/database.hpp"
#include "duckdb/main/config.hpp"

using namespace duckdb;

// Register the "quack" StorageExtension with DuckDB's DBConfig
// db_ptr is a duckdb_database (which is DuckDB*)
extern "C" int32_t quack_cpp_register_storage_ext(void *db_ptr, const char *ext_name) {
    if (!db_ptr || !ext_name) return -1;

    // duckdb_database is DuckDB*
    auto &duckdb_instance = *reinterpret_cast<DuckDB*>(db_ptr);
    if (!duckdb_instance.instance) return -2;

    auto &config = duckdb_instance.instance->config;
    auto extension = make_shared_ptr<QuackStorageExtension>();
    StorageExtension::Register(config, ext_name, std::move(extension));
    return 0;
}
