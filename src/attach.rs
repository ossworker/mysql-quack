/// quack_attach / quack_detach — 通过 Schema + Views 实现 ATTACH 远程 DuckDB
///
/// 核心思路:
///   quack_attach(uri, alias) 创建名为 alias 的 schema，
///   在其中创建视图引用 quack_query，使 FROM alias.table 生效
///
/// 用法:
///   SELECT * FROM quack_attach('quack:localhost:9494?token=xxx', alias := 'remote');
///   SELECT * FROM remote.hello;          -- schema.view 查询
///   SELECT * FROM quack_detach('remote');
use duckdb::{
    core::{DataChunkHandle, Inserter, LogicalTypeHandle, LogicalTypeId},
    vtab::{BindInfo, InitInfo, TableFunctionInfo, VTab},
    Result,
};

use crate::{
    storage::catalog::QuackCatalog,
    uri::QuackUri,
};

// ══════════════════════════════════════════════════════════════
// DDL 辅助：从 CONN_POOL 借连接执行 DDL
// ══════════════════════════════════════════════════════════════

fn execute_ddl(sql: &str) -> Result<(), String> {
    let conn_ptr = crate::CONN_POOL.lock().unwrap().pop()
        .ok_or("No available connection in pool for DDL")?;

    let conn = conn_ptr as duckdb::ffi::duckdb_connection;
    let c_sql = std::ffi::CString::new(sql).map_err(|e| format!("Invalid SQL: {}", e))?;
    let mut result: duckdb::ffi::duckdb_result = unsafe { std::mem::zeroed() };

    let rc = unsafe { duckdb::ffi::duckdb_query(conn, c_sql.as_ptr(), &mut result) };
    let err_msg = if rc != duckdb::ffi::DuckDBSuccess {
        unsafe {
            let err_ptr = duckdb::ffi::duckdb_result_error(&mut result);
            if err_ptr.is_null() {
                Some("DDL execution failed".to_string())
            } else {
                let s = std::ffi::CStr::from_ptr(err_ptr).to_string_lossy().into_owned();
                Some(s)
            }
        }
    } else {
        None
    };
    unsafe { duckdb::ffi::duckdb_destroy_result(&mut result) };

    // 归还连接
    {
        let mut pool = crate::CONN_POOL.lock().unwrap();
        pool.push(conn as usize);
    }

    match err_msg {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

// ══════════════════════════════════════════════════════════════
// quack_attach(uri VARCHAR, [alias VARCHAR])
// ══════════════════════════════════════════════════════════════

#[repr(C)]
pub struct QuackAttachBindData {
    catalog: QuackCatalog,
    alias: String,
    full_uri_with_token: String,
}

pub struct QuackAttachDoneData {
    done: std::sync::atomic::AtomicBool,
}

pub struct QuackAttachVTab;

impl VTab for QuackAttachVTab {
    type InitData = QuackAttachDoneData;
    type BindData = QuackAttachBindData;

    fn bind(bind: &BindInfo) -> Result<Self::BindData, Box<dyn std::error::Error>> {
        let uri_str = bind.get_parameter(0).to_string();
        let alias = bind
            .get_named_parameter("alias")
            .map(|v| v.to_string())
            .unwrap_or_else(|| "quack_remote".to_string());

        let uri = QuackUri::with_ssl(&uri_str, false)
            .map_err(|e| format!("Invalid URI: {}", e))?;

        let token = uri.token.clone()
            .ok_or("Token required in URI (quack:host:port?token=xxx)")?;

        let full_uri_with_token = format!("quack:{}:{}?token={}", uri.host, uri.port, token);

        let catalog = QuackCatalog::connect(&uri, &token)
            .map_err(|e| format!("Failed to connect to remote: {}", e))?;

        // bind 阶段验证连通性
        let _views = build_view_names(&catalog);

        bind.add_result_column("schema_name", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("table_name", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("local_view", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("status", LogicalTypeHandle::from(LogicalTypeId::Varchar));

        Ok(QuackAttachBindData {
            catalog,
            alias,
            full_uri_with_token,
        })
    }

    fn init(_: &InitInfo) -> Result<Self::InitData, Box<dyn std::error::Error>> {
        Ok(QuackAttachDoneData {
            done: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn func(
        func: &TableFunctionInfo<Self>,
        output: &mut DataChunkHandle,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::sync::atomic::Ordering;
        let bind_data = func.get_bind_data();
        let init_data = func.get_init_data();

        if !init_data.done.swap(true, Ordering::Relaxed) {
            let views_to_create = build_view_names(&bind_data.catalog);
            let alias = &bind_data.alias;
            let full_uri = &bind_data.full_uri_with_token;

            // 创建 schema
            let create_schema_sql = format!("CREATE SCHEMA IF NOT EXISTS \"{}\"", alias);
            if let Err(e) = execute_ddl(&create_schema_sql) {
                let col0 = output.flat_vector(0);
                let col1 = output.flat_vector(1);
                let col2 = output.flat_vector(2);
                let col3 = output.flat_vector(3);
                col0.insert(0, "");
                col1.insert(0, "");
                col2.insert(0, "");
                col3.insert(0, format!("ERROR: {}", e).as_str());
                output.set_len(1);
                return Ok(());
            }

            // 创建视图并收集结果
            let mut results: Vec<(String, String, String, String)> = Vec::new();
            for (schema_name, table_name, local_view_name) in &views_to_create {
                let inner_sql = format!("SELECT * FROM \"{}\".\"{}\"", schema_name, table_name);
                let escaped_sql = inner_sql.replace("'", "''");
                let view_sql = format!(
                    "CREATE OR REPLACE VIEW \"{}\".\"{}\" AS SELECT * FROM quack_query('{}', '{}')",
                    alias, local_view_name, full_uri, escaped_sql
                );

                let status = match execute_ddl(&view_sql) {
                    Ok(()) => "OK".to_string(),
                    Err(e) => format!("ERROR: {}", e),
                };
                results.push((schema_name.clone(), table_name.clone(), local_view_name.clone(), status));
            }

            // 输出结果行
            let row_count = results.len().min(2048);
            let col0 = output.flat_vector(0);
            let col1 = output.flat_vector(1);
            let col2 = output.flat_vector(2);
            let col3 = output.flat_vector(3);
            for (i, (schema_name, table_name, local_view, status)) in results.iter().enumerate().take(row_count) {
                col0.insert(i, schema_name.as_str());
                col1.insert(i, table_name.as_str());
                col2.insert(i, local_view.as_str());
                col3.insert(i, status.as_str());
            }
            output.set_len(row_count);
        } else {
            output.set_len(0);
        }
        Ok(())
    }

    fn parameters() -> Option<Vec<LogicalTypeHandle>> {
        Some(vec![LogicalTypeHandle::from(LogicalTypeId::Varchar)])
    }

    fn named_parameters() -> Option<Vec<(String, LogicalTypeHandle)>> {
        Some(vec![(
            "alias".to_string(),
            LogicalTypeHandle::from(LogicalTypeId::Varchar),
        )])
    }
}

/// 构建视图名列表，处理跨 schema 同名表冲突
fn build_view_names(catalog: &QuackCatalog) -> Vec<(String, String, String)> {
    let mut name_schemas: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let mut all_tables: Vec<(String, String)> = Vec::new();

    for schema in &catalog.schemas {
        for table in &schema.tables {
            all_tables.push((schema.schema_name.clone(), table.table_name.clone()));
            name_schemas.entry(table.table_name.clone())
                .or_default()
                .push(schema.schema_name.clone());
        }
    }

    let mut views: Vec<(String, String, String)> = Vec::new();
    for (schema_name, table_name) in &all_tables {
        let local_view_name = if name_schemas[table_name].len() > 1 {
            format!("{}__{}", schema_name, table_name)
        } else {
            table_name.clone()
        };
        views.push((schema_name.clone(), table_name.clone(), local_view_name));
    }
    views
}

// ══════════════════════════════════════════════════════════════
// quack_detach(alias VARCHAR)
// ══════════════════════════════════════════════════════════════

#[repr(C)]
pub struct QuackDetachBindData {
    alias: String,
}

pub struct QuackDetachDoneData {
    done: std::sync::atomic::AtomicBool,
}

pub struct QuackDetachVTab;

impl VTab for QuackDetachVTab {
    type InitData = QuackDetachDoneData;
    type BindData = QuackDetachBindData;

    fn bind(bind: &BindInfo) -> Result<Self::BindData, Box<dyn std::error::Error>> {
        let alias = bind.get_parameter(0).to_string();
        bind.add_result_column("status", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        Ok(QuackDetachBindData { alias })
    }

    fn init(_: &InitInfo) -> Result<Self::InitData, Box<dyn std::error::Error>> {
        Ok(QuackDetachDoneData {
            done: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn func(
        func: &TableFunctionInfo<Self>,
        output: &mut DataChunkHandle,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::sync::atomic::Ordering;
        let bind_data = func.get_bind_data();
        let init_data = func.get_init_data();
        if init_data.done.swap(true, Ordering::Relaxed) {
            output.set_len(0);
            return Ok(());
        }

        let sql = format!("DROP SCHEMA IF EXISTS \"{}\" CASCADE", bind_data.alias);
        let status = match execute_ddl(&sql) {
            Ok(()) => format!("Detached '{}'", bind_data.alias),
            Err(e) => format!("Error: {}", e),
        };

        let col0 = output.flat_vector(0);
        col0.insert(0, status.as_str());
        output.set_len(1);
        Ok(())
    }

    fn parameters() -> Option<Vec<LogicalTypeHandle>> {
        Some(vec![LogicalTypeHandle::from(LogicalTypeId::Varchar)])
    }
}
