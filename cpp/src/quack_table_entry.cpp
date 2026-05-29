//===----------------------------------------------------------------------===//
// quack_table_entry.cpp
//===----------------------------------------------------------------------===//
#include "quack_table_entry.hpp"
#include "quack_catalog.hpp"
#include "quack_ffi.hpp"

#include "duckdb/common/exception.hpp"
#include "duckdb/function/table_function.hpp"
#include "duckdb/storage/table_storage_info.hpp"
#include "duckdb/common/types/data_chunk.hpp"
#include "duckdb/common/types/vector.hpp"
#include "duckdb/common/string_util.hpp"

namespace duckdb {

// ── Scan state: holds the QuackScanResult handle ──────────────────────────

struct QuackScanGlobalState : public GlobalTableFunctionState {
    QuackScanResult *scan_result = nullptr;
    bool started = false;

    ~QuackScanGlobalState() override {
        if (scan_result) {
            quack_ffi_scan_free(scan_result);
            scan_result = nullptr;
        }
    }
};

// ── Quack scan function ───────────────────────────────────────────────────

static void QuackScanFunction(ClientContext &context, TableFunctionInput &data, DataChunk &output) {
    auto &bind_data = data.bind_data->Cast<QuackScanBindData>();
    auto *global = static_cast<QuackScanGlobalState *>(data.global_state.get());

    if (!global->started) {
        global->scan_result = quack_ffi_scan_start(bind_data.uri.c_str(), bind_data.sql.c_str());
        global->started = true;
        if (!global->scan_result) {
            throw IOException("Failed to start scan from remote DuckDB: %s", bind_data.uri);
        }
    }

    if (!global->scan_result) {
        output.SetCardinality(0);
        return;
    }

    // Fetch a chunk of rows (max STANDARD_VECTOR_SIZE = 2048)
    const int32_t max_rows = STANDARD_VECTOR_SIZE;
    auto col_count = output.ColumnCount();

    // Allocate buffers for string values
    auto values = unique_ptr<char*[]>(new char*[max_rows * col_count]);
    auto ownerships = unique_ptr<int32_t[]>(new int32_t[max_rows * col_count]);

    int32_t row_count = quack_ffi_scan_fetch(global->scan_result, max_rows, values.get(), ownerships.get());

    if (row_count <= 0) {
        output.SetCardinality(0);
        return;
    }

    // Fill DataChunk columns from string values
    for (idx_t col = 0; col < col_count; col++) {
        auto &vec = output.data[col];
        auto &type = vec.GetType();

        switch (type.id()) {
        case LogicalTypeId::VARCHAR: {
            auto str_ptr = FlatVector::GetData<string_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    str_ptr[row] = StringVector::AddString(vec, val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::INTEGER: {
            auto data_ptr = FlatVector::GetData<int32_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = atoi(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::BIGINT: {
            auto data_ptr = FlatVector::GetData<int64_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = atoll(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::SMALLINT: {
            auto data_ptr = FlatVector::GetData<int16_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (int16_t)atoi(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::TINYINT: {
            auto data_ptr = FlatVector::GetData<int8_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (int8_t)atoi(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::UBIGINT: {
            auto data_ptr = FlatVector::GetData<uint64_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (uint64_t)atoll(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::UINTEGER: {
            auto data_ptr = FlatVector::GetData<uint32_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (uint32_t)atoi(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::USMALLINT: {
            auto data_ptr = FlatVector::GetData<uint16_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (uint16_t)atoi(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::UTINYINT: {
            auto data_ptr = FlatVector::GetData<uint8_t>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (uint8_t)atoi(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::DOUBLE: {
            auto data_ptr = FlatVector::GetData<double>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = atof(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::FLOAT: {
            auto data_ptr = FlatVector::GetData<float>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (float)atof(val);
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        case LogicalTypeId::BOOLEAN: {
            auto data_ptr = FlatVector::GetData<bool>(vec);
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                const char *val = values[row * col_count + col];
                if (val && val[0] != '\0') {
                    data_ptr[row] = (val[0] == 't' || val[0] == 'T' || val[0] == '1');
                } else {
                    FlatVector::SetNull(vec, row, true);
                }
            }
            break;
        }
        default:
            // For unsupported types, write as NULL
            for (idx_t row = 0; row < (idx_t)row_count; row++) {
                FlatVector::SetNull(vec, row, true);
            }
            break;
        }
    }

    output.SetCardinality(row_count);
}

static unique_ptr<GlobalTableFunctionState> QuackScanInitGlobal(ClientContext &context,
                                                                 TableFunctionInitInput &input) {
    auto state = make_uniq<QuackScanGlobalState>();
    return std::move(state);
}

static unique_ptr<LocalTableFunctionState> QuackScanInitLocal(ExecutionContext &context,
                                                               TableFunctionInitInput &input,
                                                               GlobalTableFunctionState *global_state) {
    return nullptr;
}

// ── QuackTableEntry ─────────────────────────────────────────────────────

QuackTableEntry::QuackTableEntry(Catalog &catalog, SchemaCatalogEntry &schema,
                                   CreateTableInfo &info, string uri_p,
                                   string remote_schema_p, string remote_table_p)
    : TableCatalogEntry(catalog, schema, info),
      scan_uri(std::move(uri_p)),
      remote_schema(std::move(remote_schema_p)),
      remote_table(std::move(remote_table_p)) {
}

unique_ptr<BaseStatistics> QuackTableEntry::GetStatistics(ClientContext &, column_t) {
    return nullptr;
}

TableFunction QuackTableEntry::GetScanFunction(ClientContext &context, unique_ptr<FunctionData> &bind_data) {
    // Build the SQL query to fetch all data from this remote table
    string sql;
    if (remote_schema == "main") {
        sql = StringUtil::Format("SELECT * FROM \"%s\"", remote_table);
    } else {
        sql = StringUtil::Format("SELECT * FROM \"%s\".\"%s\"", remote_schema, remote_table);
    }

    bind_data = make_uniq<QuackScanBindData>(scan_uri, sql);

    TableFunction scan_func("quack_scan", {}, QuackScanFunction, nullptr, QuackScanInitGlobal, QuackScanInitLocal);
    scan_func.projection_pushdown = false;
    scan_func.filter_pushdown = false;
    return scan_func;
}

TableStorageInfo QuackTableEntry::GetStorageInfo(ClientContext &) {
    TableStorageInfo result;
    result.cardinality = 0;
    return result;
}

} // namespace duckdb
