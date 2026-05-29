//===----------------------------------------------------------------------===//
// quack_catalog.hpp
//
// Read-only Catalog for remote DuckDB via quack protocol
//===----------------------------------------------------------------------===//
#pragma once

#include "duckdb/catalog/catalog.hpp"
#include "duckdb/common/string_util.hpp"
#include "quack_ffi.hpp"
#include <vector>
#include <string>

namespace duckdb {

class QuackCatalog : public Catalog {
public:
    QuackCatalog(AttachedDatabase &db, string uri_p, ::QuackFFICatalog *ffi_catalog);
    ~QuackCatalog() override;

    string GetCatalogType() override { return "quack"; }
    string GetDefaultSchema() const override { return default_schema; }

    void Initialize(bool load_builtin) override;
    void ScanSchemas(ClientContext &context, std::function<void(SchemaCatalogEntry &)> callback) override;
    optional_ptr<SchemaCatalogEntry> LookupSchema(CatalogTransaction transaction,
                                                   const EntryLookupInfo &schema_lookup,
                                                   OnEntryNotFound if_not_found) override;

    optional_ptr<CatalogEntry> CreateSchema(CatalogTransaction transaction, CreateSchemaInfo &info) override;
    void DropSchema(ClientContext &context, DropInfo &info) override;

    PhysicalOperator &PlanCreateTableAs(ClientContext &context, PhysicalPlanGenerator &planner,
                                        LogicalCreateTable &op, PhysicalOperator &plan) override;
    PhysicalOperator &PlanInsert(ClientContext &context, PhysicalPlanGenerator &planner,
                                 LogicalInsert &op, optional_ptr<PhysicalOperator> plan) override;
    PhysicalOperator &PlanDelete(ClientContext &context, PhysicalPlanGenerator &planner,
                                  LogicalDelete &op, PhysicalOperator &plan) override;
    PhysicalOperator &PlanUpdate(ClientContext &context, PhysicalPlanGenerator &planner,
                                  LogicalUpdate &op, PhysicalOperator &plan) override;

    DatabaseSize GetDatabaseSize(ClientContext &context) override;
    bool InMemory() override { return true; }
    string GetDBPath() override { return uri; }

    string uri;

    static LogicalTypeId TransformStringToLogicalTypeId(const string &type_str);

private:
    string default_schema;
    struct SchemaInfo {
        string name;
        vector<string> table_names;
        vector<vector<string>> col_names;
        vector<vector<string>> col_types;
    };
    vector<SchemaInfo> schemas;
    vector<unique_ptr<SchemaCatalogEntry>> schema_entries;
};

} // namespace duckdb
