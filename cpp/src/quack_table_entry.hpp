//===----------------------------------------------------------------------===//
// quack_table_entry.hpp
//===----------------------------------------------------------------------===//
#pragma once

#include "duckdb/catalog/catalog_entry/table_catalog_entry.hpp"
#include "duckdb/function/function.hpp"

namespace duckdb {

class QuackCatalog;

class QuackTableEntry : public TableCatalogEntry {
public:
    QuackTableEntry(Catalog &catalog, SchemaCatalogEntry &schema, CreateTableInfo &info,
                    string uri_p, string remote_schema_p, string remote_table_p);

    unique_ptr<BaseStatistics> GetStatistics(ClientContext &context, column_t column_id) override;
    TableFunction GetScanFunction(ClientContext &context, unique_ptr<FunctionData> &bind_data) override;
    TableStorageInfo GetStorageInfo(ClientContext &context) override;

private:
    string scan_uri;
    string remote_schema;
    string remote_table;
};

// Bind data for quack scan function
struct QuackScanBindData : public FunctionData {
    string uri;
    string sql;

    QuackScanBindData(string uri_p, string sql_p)
        : uri(std::move(uri_p)), sql(std::move(sql_p)) {}

    unique_ptr<FunctionData> Copy() const override {
        return make_uniq<QuackScanBindData>(uri, sql);
    }

    bool Equals(const FunctionData &other_p) const override {
        auto &other = other_p.Cast<QuackScanBindData>();
        return uri == other.uri && sql == other.sql;
    }
};

} // namespace duckdb
