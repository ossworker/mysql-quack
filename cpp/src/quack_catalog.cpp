//===----------------------------------------------------------------------===//
// quack_catalog.cpp
//===----------------------------------------------------------------------===//
#include "quack_catalog.hpp"
#include "quack_schema_entry.hpp"
#include "quack_table_entry.hpp"
#include "quack_ffi.hpp"

#include "duckdb/main/attached_database.hpp"
#include "duckdb/parser/parsed_data/create_schema_info.hpp"
#include "duckdb/parser/parsed_data/create_table_info.hpp"
#include "duckdb/common/exception.hpp"
#include "duckdb/catalog/catalog_entry/schema_catalog_entry.hpp"
#include "duckdb/storage/database_size.hpp"

namespace duckdb {

QuackCatalog::QuackCatalog(AttachedDatabase &db, string uri_p, ::QuackFFICatalog *ffi_catalog)
    : Catalog(db), uri(std::move(uri_p)) {
    // Read catalog metadata from Rust FFI
    auto schema_count = quack_ffi_catalog_schema_count(ffi_catalog);
    for (int32_t s = 0; s < schema_count; s++) {
        SchemaInfo si;
        si.name = quack_ffi_catalog_schema_name(ffi_catalog, s);
        auto table_count = quack_ffi_catalog_table_count(ffi_catalog, s);
        for (int32_t t = 0; t < table_count; t++) {
            si.table_names.push_back(quack_ffi_catalog_table_name(ffi_catalog, s, t));
            vector<string> cn;
            vector<string> ct;
            auto col_count = quack_ffi_catalog_col_count(ffi_catalog, s, t);
            for (int32_t c = 0; c < col_count; c++) {
                cn.push_back(quack_ffi_catalog_col_name(ffi_catalog, s, t, c));
                ct.push_back(quack_ffi_catalog_col_type(ffi_catalog, s, t, c));
            }
            si.col_names.push_back(std::move(cn));
            si.col_types.push_back(std::move(ct));
        }
        schemas.push_back(std::move(si));
    }
    quack_ffi_free_catalog(ffi_catalog);

    if (!schemas.empty()) {
        default_schema = schemas[0].name;
    }
}

QuackCatalog::~QuackCatalog() = default;

void QuackCatalog::Initialize(bool load_builtin) {
    // Create schema entries
    for (auto &si : schemas) {
        auto create_info = make_uniq<CreateSchemaInfo>();
        create_info->schema = si.name;
        create_info->on_conflict = OnCreateConflict::IGNORE_ON_CONFLICT;

        auto schema_entry = make_uniq<QuackSchemaEntry>(*this, *create_info);

        // Create table entries within this schema
        for (size_t t = 0; t < si.table_names.size(); t++) {
            auto table_create_info = make_uniq<CreateTableInfo>();
            table_create_info->schema = si.name;
            table_create_info->table = si.table_names[t];

            // Add columns
            for (size_t c = 0; c < si.col_names[t].size(); c++) {
                auto col_type = TransformStringToLogicalTypeId(si.col_types[t][c]);
                auto logical_type = LogicalType(col_type);
                ColumnDefinition col(si.col_names[t][c], logical_type);
                table_create_info->columns.AddColumn(std::move(col));
            }

            auto table_entry = make_uniq<QuackTableEntry>(
                *this, *schema_entry, *table_create_info,
                uri, si.name, si.table_names[t]);

            schema_entry->AddTable(std::move(table_entry));
        }

        schema_entries.push_back(std::move(schema_entry));
    }
}

LogicalTypeId QuackCatalog::TransformStringToLogicalTypeId(const string &type_str) {
    auto lower = StringUtil::Lower(type_str);
    if (lower == "boolean" || lower == "bool") return LogicalTypeId::BOOLEAN;
    if (lower == "tinyint") return LogicalTypeId::TINYINT;
    if (lower == "smallint" || lower == "int2") return LogicalTypeId::SMALLINT;
    if (lower == "integer" || lower == "int" || lower == "int4" || lower == "signed") return LogicalTypeId::INTEGER;
    if (lower == "bigint" || lower == "int8") return LogicalTypeId::BIGINT;
    if (lower == "utinyint") return LogicalTypeId::UTINYINT;
    if (lower == "usmallint") return LogicalTypeId::USMALLINT;
    if (lower == "uinteger") return LogicalTypeId::UINTEGER;
    if (lower == "ubigint") return LogicalTypeId::UBIGINT;
    if (lower == "float" || lower == "float4" || lower == "real") return LogicalTypeId::FLOAT;
    if (lower == "double" || lower == "float8") return LogicalTypeId::DOUBLE;
    if (lower == "varchar" || lower == "text" || lower == "string" || lower == "char" || lower == "bpchar") return LogicalTypeId::VARCHAR;
    if (lower == "blob" || lower == "bytea" || lower == "binary" || lower == "varbinary") return LogicalTypeId::BLOB;
    if (lower == "date") return LogicalTypeId::DATE;
    if (lower == "time") return LogicalTypeId::TIME;
    if (lower == "timestamp" || lower == "datetime") return LogicalTypeId::TIMESTAMP;
    if (lower == "timestamptz") return LogicalTypeId::TIMESTAMP_TZ;
    if (lower == "interval") return LogicalTypeId::INTERVAL;
    if (lower == "uuid") return LogicalTypeId::UUID;
    if (lower == "decimal" || lower == "numeric") return LogicalTypeId::DECIMAL;
    // Default to VARCHAR for unknown types
    return LogicalTypeId::VARCHAR;
}

void QuackCatalog::ScanSchemas(ClientContext &context, std::function<void(SchemaCatalogEntry &)> callback) {
    for (auto &schema : schema_entries) {
        callback(*schema);
    }
}

optional_ptr<SchemaCatalogEntry> QuackCatalog::LookupSchema(CatalogTransaction transaction,
                                                             const EntryLookupInfo &schema_lookup,
                                                             OnEntryNotFound if_not_found) {
    auto schema_name = schema_lookup.GetEntryName();
    for (auto &schema : schema_entries) {
        if (schema->name == schema_name) {
            return schema.get();
        }
    }
    if (if_not_found != OnEntryNotFound::RETURN_NULL) {
        throw BinderException("Schema with name \"%s\" not found in quack catalog", schema_name);
    }
    return nullptr;
}

optional_ptr<CatalogEntry> QuackCatalog::CreateSchema(CatalogTransaction, CreateSchemaInfo &) {
    throw NotImplementedException("CREATE SCHEMA is not supported in quack catalog");
}

void QuackCatalog::DropSchema(ClientContext &, DropInfo &) {
    throw NotImplementedException("DROP SCHEMA is not supported in quack catalog");
}

PhysicalOperator &QuackCatalog::PlanCreateTableAs(ClientContext &, PhysicalPlanGenerator &,
                                                   LogicalCreateTable &, PhysicalOperator &) {
    throw NotImplementedException("CREATE TABLE AS is not supported in quack catalog");
}

PhysicalOperator &QuackCatalog::PlanInsert(ClientContext &, PhysicalPlanGenerator &,
                                            LogicalInsert &, optional_ptr<PhysicalOperator>) {
    throw NotImplementedException("INSERT is not supported in quack catalog");
}

PhysicalOperator &QuackCatalog::PlanDelete(ClientContext &, PhysicalPlanGenerator &,
                                            LogicalDelete &, PhysicalOperator &) {
    throw NotImplementedException("DELETE is not supported in quack catalog");
}

PhysicalOperator &QuackCatalog::PlanUpdate(ClientContext &, PhysicalPlanGenerator &,
                                            LogicalUpdate &, PhysicalOperator &) {
    throw NotImplementedException("UPDATE is not supported in quack catalog");
}

DatabaseSize QuackCatalog::GetDatabaseSize(ClientContext &) {
    DatabaseSize size;
    size.bytes = 0;
    return size;
}

} // namespace duckdb
