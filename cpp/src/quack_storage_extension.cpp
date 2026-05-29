//===----------------------------------------------------------------------===//
// quack_storage_extension.cpp
//===----------------------------------------------------------------------===//
#include "quack_storage_extension.hpp"
#include "quack_catalog.hpp"
#include "quack_transaction_manager.hpp"
#include "quack_ffi.hpp"

#include "duckdb/main/attached_database.hpp"
#include "duckdb/main/config.hpp"
#include "duckdb/parser/parsed_data/attach_info.hpp"

namespace duckdb {

static unique_ptr<Catalog> QuackAttach(optional_ptr<StorageExtensionInfo> storage_info,
                                        ClientContext &context, AttachedDatabase &db,
                                        const string &name, AttachInfo &info,
                                        AttachOptions &options) {
    // Call Rust FFI to get catalog metadata
    // DuckDB strips the "quack:" prefix from info.path, so we need to add it back
    // for the Rust FFI which expects "quack:host:port?token=..." format
    string quack_path = "quack:" + info.path;
    auto *ffi_cat = quack_ffi_get_catalog(quack_path.c_str());
    if (!ffi_cat) {
        throw IOException("Failed to connect to remote DuckDB at: %s", info.path);
    }

    // QuackCatalog constructor reads metadata from ffi_cat and frees it
    auto catalog = make_uniq<QuackCatalog>(db, quack_path, ffi_cat);
    return std::move(catalog);
}

static unique_ptr<TransactionManager> QuackCreateTransactionManager(
    optional_ptr<StorageExtensionInfo> storage_info, AttachedDatabase &db, Catalog &catalog) {
    return make_uniq<QuackTransactionManager>(db);
}

QuackStorageExtension::QuackStorageExtension() {
    attach = QuackAttach;
    create_transaction_manager = QuackCreateTransactionManager;
}

} // namespace duckdb
