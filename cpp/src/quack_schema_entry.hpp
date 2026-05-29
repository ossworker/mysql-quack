//===----------------------------------------------------------------------===//
// quack_schema_entry.hpp
//
// Schema entry for quack catalog
//===----------------------------------------------------------------------===//
#pragma once

#include "duckdb/catalog/catalog_entry/schema_catalog_entry.hpp"

namespace duckdb {

class QuackCatalog;

struct QuackTableInfo {
    string schema_name;
    string table_name;
    vector<string> col_names;
    vector<string> col_types;
};

class QuackSchemaEntry : public SchemaCatalogEntry {
public:
    QuackSchemaEntry(Catalog &catalog, CreateSchemaInfo &info);

    void Scan(ClientContext &context, CatalogType type,
              const std::function<void(CatalogEntry &)> &callback) override;
    void Scan(CatalogType type, const std::function<void(CatalogEntry &)> &callback) override;

    optional_ptr<CatalogEntry> CreateIndex(CatalogTransaction transaction, CreateIndexInfo &info,
                                            TableCatalogEntry &table) override;
    optional_ptr<CatalogEntry> CreateFunction(CatalogTransaction transaction, CreateFunctionInfo &info) override;
    optional_ptr<CatalogEntry> CreateTable(CatalogTransaction transaction, BoundCreateTableInfo &info) override;
    optional_ptr<CatalogEntry> CreateView(CatalogTransaction transaction, CreateViewInfo &info) override;
    optional_ptr<CatalogEntry> CreateSequence(CatalogTransaction transaction, CreateSequenceInfo &info) override;
    optional_ptr<CatalogEntry> CreateTableFunction(CatalogTransaction transaction,
                                                     CreateTableFunctionInfo &info) override;
    optional_ptr<CatalogEntry> CreateCopyFunction(CatalogTransaction transaction,
                                                    CreateCopyFunctionInfo &info) override;
    optional_ptr<CatalogEntry> CreatePragmaFunction(CatalogTransaction transaction,
                                                      CreatePragmaFunctionInfo &info) override;
    optional_ptr<CatalogEntry> CreateCollation(CatalogTransaction transaction, CreateCollationInfo &info) override;
    optional_ptr<CatalogEntry> CreateType(CatalogTransaction transaction, CreateTypeInfo &info) override;

    optional_ptr<CatalogEntry> LookupEntry(CatalogTransaction transaction,
                                            const EntryLookupInfo &lookup_info) override;
    void DropEntry(ClientContext &context, DropInfo &info) override;
    void Alter(CatalogTransaction transaction, AlterInfo &info) override;

    void AddTable(unique_ptr<CatalogEntry> table_entry);

private:
    unordered_map<string, reference<CatalogEntry>> tables;
    vector<unique_ptr<CatalogEntry>> table_entries;
};

} // namespace duckdb
