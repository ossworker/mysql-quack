//===----------------------------------------------------------------------===//
// quack_storage_extension.hpp
//
// DuckDB StorageExtension for ATTACH 'quack:...' AS alias
//===----------------------------------------------------------------------===//
#pragma once

#include "duckdb/storage/storage_extension.hpp"

namespace duckdb {

class QuackStorageExtension : public StorageExtension {
public:
    QuackStorageExtension();
};

} // namespace duckdb
