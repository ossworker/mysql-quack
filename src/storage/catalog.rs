/// Catalog — 对应 C++ quack_catalog.cpp
///
/// ATTACH 'quack:localhost' AS remote;
/// 之后 SELECT * FROM remote.schema.table 会走这里
use std::sync::Arc;
use crate::client::{connect_to_server, QuackClientConnection};
use crate::message::{self, QuackMessage};
use crate::uri::QuackUri;

/// 远程 Catalog 的本地表示
pub struct QuackCatalog {
    pub uri: QuackUri,
    pub client_conn: Arc<QuackClientConnection>,
    pub schemas: Vec<SchemaInfo>,
}

#[derive(Clone, Debug)]
pub struct SchemaInfo {
    pub catalog_name: String,
    pub schema_name: String,
    pub tables: Vec<TableInfo>,
}

#[derive(Clone, Debug)]
pub struct TableInfo {
    pub schema_name: String,
    pub table_name: String,
    pub column_names: Vec<String>,
    pub column_types: Vec<String>,
    /// "table" 或 "view"
    pub object_type: String,
}

impl QuackCatalog {
    pub fn connect(uri: &QuackUri, token: &str) -> Result<Self, String> {
        let client_conn = connect_to_server(uri, token)?;
        let mut catalog = Self {
            uri: uri.clone(),
            client_conn,
            schemas: Vec::new(),
        };
        catalog.load_catalog()?;
        Ok(catalog)
    }

    pub fn load_catalog(&mut self) -> Result<(), String> {
        // 查询 schema 列表
        let schema_sql = "SELECT catalog_name, schema_name \
            FROM information_schema.schemata \
            WHERE catalog_name NOT IN ('system', 'temp') \
            ORDER BY ALL";

        let schema_rows = self.execute_command(schema_sql)?;

    // 查询表/视图列表（过滤掉 duckdb_/sqlite_/pragma_ 系统表）
    let table_sql = "SELECT schema_name, table_name, 'table' \
        FROM duckdb_tables() \
        WHERE NOT starts_with(table_name, 'duckdb_') \
          AND NOT starts_with(table_name, 'sqlite_') \
          AND NOT starts_with(table_name, 'pragma_') \
        UNION ALL \
        SELECT schema_name, view_name, 'view' \
        FROM duckdb_views() \
        WHERE NOT starts_with(view_name, 'duckdb_') \
          AND NOT starts_with(view_name, 'sqlite_') \
          AND NOT starts_with(view_name, 'pragma_')";

        let table_rows = self.execute_command(table_sql)?;

        // 查询列信息
        let col_sql = "SELECT table_schema, table_name, column_name, data_type \
            FROM information_schema.columns \
            WHERE table_catalog NOT IN ('system', 'temp') \
            ORDER BY table_schema, table_name, ordinal_position";

        let col_rows = self.execute_command(col_sql)?;

        // 构建 schema 列表
        let mut schemas: Vec<SchemaInfo> = Vec::new();
        for row in &schema_rows {
            if row.len() >= 2 {
                let catalog_name = row[0].to_string_lossy();
                let schema_name = row[1].to_string_lossy();
                schemas.push(SchemaInfo {
                    catalog_name,
                    schema_name,
                    tables: Vec::new(),
                });
            }
        }

        // 将表填充到对应的 schema
        for row in &table_rows {
            if row.len() >= 3 {
                let schema_name = row[0].to_string_lossy();
                let table_name = row[1].to_string_lossy();
                let obj_type = row[2].to_string_lossy();
                if let Some(schema) = schemas.iter_mut().find(|s| s.schema_name == schema_name) {
                    // 查找该表的列信息
                    let mut column_names = Vec::new();
                    let mut column_types = Vec::new();
                    for col_row in &col_rows {
                        if col_row.len() >= 4 {
                            let col_schema = col_row[0].to_string_lossy();
                            let col_table = col_row[1].to_string_lossy();
                            if col_schema == schema_name && col_table == table_name {
                                column_names.push(col_row[2].to_string_lossy());
                                column_types.push(col_row[3].to_string_lossy());
                            }
                        }
                    }
                    schema.tables.push(TableInfo {
                        schema_name: schema_name.clone(),
                        table_name,
                        column_names,
                        column_types,
                        object_type: obj_type,
                    });
                }
            }
        }

        self.schemas = schemas;
        Ok(())
    }

    /// 执行远程命令，返回行列表（每行是 Value 向量）
    pub fn execute_command(&self, sql: &str) -> Result<Vec<Vec<RowValue>>, String> {
        let req = message::make_prepare_request(&self.client_conn.connection_id, sql);
        let resp = self.client_conn.request(&req)?;

        let (mut chunks, needs_more, uuid) = match resp {
            QuackMessage::PrepareResponse(p) => (p.chunks, p.needs_more_fetch, p.result_uuid),
            _ => return Err("Unexpected response from server".to_string()),
        };

        // 处理分页：如果 needs_more_fetch，继续拉取
        if needs_more {
            loop {
                let fetch_req = message::make_fetch_request(&self.client_conn.connection_id, uuid);
                let fetch_resp = self.client_conn.request_with_types(&fetch_req, &[])?;
                match fetch_resp {
                    QuackMessage::FetchResponse(fr) => {
                        if fr.chunks.is_empty() {
                            break;
                        }
                        chunks.extend(fr.chunks);
                    }
                    _ => break,
                }
            }
        }

        let mut result: Vec<Vec<RowValue>> = Vec::new();
        for chunk in &chunks {
            for row in 0..chunk.row_count {
                let mut row_data = Vec::new();
                for col in &chunk.columns {
                    let v = col.get(row).cloned().unwrap_or(crate::message::Value::Null);
                    row_data.push(RowValue(v));
                }
                result.push(row_data);
            }
        }
        Ok(result)
    }

    pub fn find_schema(&self, schema_name: &str) -> Option<&SchemaInfo> {
        self.schemas.iter().find(|s| s.schema_name == schema_name)
    }

    pub fn find_table(&self, schema_name: &str, table_name: &str) -> Option<&TableInfo> {
        self.find_schema(schema_name)
            .and_then(|s| s.tables.iter().find(|t| t.table_name == table_name))
    }
}

/// 行值包装（支持 to_string_lossy）
#[derive(Clone, Debug)]
pub struct RowValue(pub crate::message::Value);

impl RowValue {
    pub fn to_string_lossy(&self) -> String {
        match &self.0 {
            crate::message::Value::Varchar(s) => s.clone(),
            crate::message::Value::Int8(n) => n.to_string(),
            crate::message::Value::Int16(n) => n.to_string(),
            crate::message::Value::Int32(n) => n.to_string(),
            crate::message::Value::Int64(n) => n.to_string(),
            crate::message::Value::UInt8(n) => n.to_string(),
            crate::message::Value::UInt16(n) => n.to_string(),
            crate::message::Value::UInt32(n) => n.to_string(),
            crate::message::Value::UInt64(n) => n.to_string(),
            crate::message::Value::Boolean(b) => b.to_string(),
            crate::message::Value::Null => String::new(),
            _ => String::new(),
        }
    }
}
