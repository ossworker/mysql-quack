//===----------------------------------------------------------------------===//
// quack_schema_entry.cpp
//===----------------------------------------------------------------------===//
#include "quack_schema_entry.hpp"
#include "quack_catalog.hpp"

#include "duckdb/common/exception.hpp"
#include "duckdb/catalog/catalog_entry/table_catalog_entry.hpp"

namespace duckdb {

QuackSchemaEntry::QuackSchemaEntry(Catalog &catalog, CreateSchemaInfo &info)
    : SchemaCatalogEntry(catalog, info) {
}

void QuackSchemaEntry::Scan(ClientContext &context, CatalogType type,
                             const std::function<void(CatalogEntry &)> &callback) {
    if (type == CatalogType::TABLE_ENTRY) {
        for (auto &entry : table_entries) {
            callback(*entry);
        }
    }
}

void QuackSchemaEntry::Scan(CatalogType type,
                             const std::function<void(CatalogEntry &)> &callback) {
    if (type == CatalogType::TABLE_ENTRY) {
        for (auto &entry : table_entries) {
            callback(*entry);
        }
    }
}

optional_ptr<CatalogEntry> QuackSchemaEntry::LookupEntry(CatalogTransaction transaction,
                                                          const EntryLookupInfo &lookup_info) {
    auto entry_type = lookup_info.GetCatalogType();
    if (entry_type == CatalogType::TABLE_ENTRY) {
        auto entry_name = lookup_info.GetEntryName();
        auto it = tables.find(entry_name);
        if (it != tables.end()) {
            return &it->second.get();
        }
    }
    return nullptr;
}

void QuackSchemaEntry::AddTable(unique_ptr<CatalogEntry> table_entry) {
    auto &name = table_entry->name;
    auto &ref = *table_entry;
    tables.emplace(name, ref);
    table_entries.push_back(std::move(table_entry));
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateIndex(CatalogTransaction, CreateIndexInfo &, TableCatalogEntry &) {
    throw NotImplementedException("CREATE INDEX is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateFunction(CatalogTransaction, CreateFunctionInfo &) {
    throw NotImplementedException("CREATE FUNCTION is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateTable(CatalogTransaction, BoundCreateTableInfo &) {
    throw NotImplementedException("CREATE TABLE is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateView(CatalogTransaction, CreateViewInfo &) {
    throw NotImplementedException("CREATE VIEW is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateSequence(CatalogTransaction, CreateSequenceInfo &) {
    throw NotImplementedException("CREATE SEQUENCE is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateTableFunction(CatalogTransaction, CreateTableFunctionInfo &) {
    throw NotImplementedException("CREATE TABLE FUNCTION is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateCopyFunction(CatalogTransaction, CreateCopyFunctionInfo &) {
    throw NotImplementedException("CREATE COPY FUNCTION is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreatePragmaFunction(CatalogTransaction, CreatePragmaFunctionInfo &) {
    throw NotImplementedException("CREATE PRAGMA FUNCTION is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateCollation(CatalogTransaction, CreateCollationInfo &) {
    throw NotImplementedException("CREATE COLLATION is not supported in quack catalog");
}

optional_ptr<CatalogEntry> QuackSchemaEntry::CreateType(CatalogTransaction, CreateTypeInfo &) {
    throw NotImplementedException("CREATE TYPE is not supported in quack catalog");
}

void QuackSchemaEntry::DropEntry(ClientContext &, DropInfo &) {
    throw NotImplementedException("DROP is not supported in quack catalog");
}

void QuackSchemaEntry::Alter(CatalogTransaction, AlterInfo &) {
    throw NotImplementedException("ALTER is not supported in quack catalog");
}

} // namespace duckdb
