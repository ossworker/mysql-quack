/// quack DuckDB 扩展入口
///
/// 对应 C++ quack_extension.cpp
///
/// 注册的函数:
///   quack_query(uri, sql)         — 直接查询远程 DuckDB
///   quack_serve([uri])            — 启动 Quack HTTP 服务器
///   quack_serve(uri)              — 启动（带 uri 参数版）
///   quack_stop(uri)               — 停止服务器
///   quack_server_list()           — 列出活跃服务器
extern crate duckdb;
extern crate libduckdb_sys;

pub mod attach;
pub mod client;
pub mod ffi;
pub mod message;
pub mod scan;
pub mod server;
pub mod storage;
pub mod uri;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use duckdb::{
    core::{DataChunkHandle, Inserter, LogicalTypeHandle, LogicalTypeId},
    vtab::{BindInfo, InitInfo, TableFunctionInfo, VTab},
    Connection, Result,
};

use crate::{server::HttpQuackServer, uri::QuackUri};

// ── 全局服务器注册表 ──────────────────────────────────────────

static SERVERS: std::sync::LazyLock<Mutex<HashMap<String, Arc<HttpQuackServer>>>> =
    std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

// ── 全局数据库连接池（在扩展入口点的主线程中预创建，避免跨线程 duckdb_connect 限制）──
// 存储 duckdb_connection 原始指针（usize），连接线程直接取出使用

static CONN_POOL: std::sync::LazyLock<Mutex<Vec<usize>>> =
    std::sync::LazyLock::new(|| Mutex::new(Vec::new()));

// ══════════════════════════════════════════════════════════════
// quack_serve([uri := 'quack:localhost']) — 支持可选具名参数
// 用法：
//   SELECT * FROM quack_serve();
//   SELECT * FROM quack_serve(uri := 'quack:localhost');
//   SELECT * FROM quack_serve(uri := 'quack:myhost:9999');
// ══════════════════════════════════════════════════════════════

#[repr(C)]
struct QuackServeBindData {
    listen_uri: String,
    token: String,
}

#[repr(C)]
struct QuackServeDoneData {
    done: std::sync::atomic::AtomicBool,
}

struct QuackServeVTab;

impl VTab for QuackServeVTab {
    type InitData = QuackServeDoneData;
    type BindData = QuackServeBindData;

    fn bind(bind: &BindInfo) -> Result<Self::BindData, Box<dyn std::error::Error>> {
        let default_token = uuid::Uuid::new_v4().to_string().replace('-', "");
        let token = bind
            .get_named_parameter("token")
            .map(|v| v.to_string())
            .unwrap_or(default_token);
        // DuckDB Table Function 的位置参数是强制的，无法实现可选。
        // 因此 quack_serve 只通过可选的具名参数 uri 传入，默认 quack:localhost。
        let uri_str = bind
            .get_named_parameter("uri")
            .map(|v| v.to_string())
            .unwrap_or_else(|| "quack:localhost".to_string());
        bind.add_result_column("listen_uri", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("listen_url", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("auth_token", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        Ok(QuackServeBindData {
            listen_uri: uri_str,
            token,
        })
    }

    fn init(_: &InitInfo) -> Result<Self::InitData, Box<dyn std::error::Error>> {
        Ok(QuackServeDoneData {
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
        start_server_and_write_output(
            &bind_data.listen_uri,
            &bind_data.token,
            output,
        )
    }

    fn parameters() -> Option<Vec<LogicalTypeHandle>> {
        // 不声明位置参数，只通过具名参数传入 uri
        None
    }

    fn named_parameters() -> Option<Vec<(String, LogicalTypeHandle)>> {
        Some(vec![
            ("uri".to_string(), LogicalTypeHandle::from(LogicalTypeId::Varchar)),
            ("token".to_string(), LogicalTypeHandle::from(LogicalTypeId::Varchar)),
        ])
    }
}

fn start_server_and_write_output(
    listen_uri: &str,
    token: &str,
    output: &mut DataChunkHandle,
) -> Result<(), Box<dyn std::error::Error>> {
    let uri = QuackUri::with_ssl(listen_uri, false)
        .map_err(|e| format!("Invalid URI: {}", e))?;

    // 检查是否已有同地址的服务
    {
        let servers = SERVERS.lock().unwrap();
        if servers.contains_key(&uri.canonical_uri()) {
            return Err(format!("Server already exists for {}", uri.canonical_uri()).into());
        }
    }

    let server =
        HttpQuackServer::new(uri.clone(), token.to_string())
            .map_err(|e| format!("Failed to start server: {}", e))?;

    {
        let mut servers = SERVERS.lock().unwrap();
        servers.insert(uri.canonical_uri(), server);
    }

    let col0 = output.flat_vector(0);
    let col1 = output.flat_vector(1);
    let col2 = output.flat_vector(2);
    col0.insert(0, uri.uri.as_str());
    col1.insert(0, uri.http.as_str());
    col2.insert(0, token);
    output.set_len(1);
    Ok(())
}

// ══════════════════════════════════════════════════════════════
// quack_stop(uri VARCHAR) — 停止服务器
// ══════════════════════════════════════════════════════════════

#[repr(C)]
struct QuackStopBindData {
    listen_uri: String,
}

struct QuackStopVTab;

impl VTab for QuackStopVTab {
    type InitData = QuackServeDoneData;
    type BindData = QuackStopBindData;

    fn bind(bind: &BindInfo) -> Result<Self::BindData, Box<dyn std::error::Error>> {
        let uri_str = bind.get_parameter(0).to_string();
        bind.add_result_column("status", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        Ok(QuackStopBindData { listen_uri: uri_str })
    }

    fn init(_: &InitInfo) -> Result<Self::InitData, Box<dyn std::error::Error>> {
        Ok(QuackServeDoneData {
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

        let uri = QuackUri::with_ssl(&bind_data.listen_uri, false)
            .map_err(|e| format!("Invalid URI: {}", e))?;

        let status = {
            let mut servers = SERVERS.lock().unwrap();
            if let Some(server) = servers.remove(&uri.canonical_uri()) {
                server.stop_accepting();
                format!("Stopped listening on {}", uri.uri)
            } else {
                format!("No server found listening on {}", uri.uri)
            }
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

// ══════════════════════════════════════════════════════════════
// quack_server_list() — 列出所有活跃服务器
// ══════════════════════════════════════════════════════════════

struct QuackServerListBindData;
struct QuackServerListVTab;

impl VTab for QuackServerListVTab {
    type InitData = QuackServeDoneData;
    type BindData = QuackServerListBindData;

    fn bind(bind: &BindInfo) -> Result<Self::BindData, Box<dyn std::error::Error>> {
        bind.add_result_column("listen_uri", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("listen_url", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("host", LogicalTypeHandle::from(LogicalTypeId::Varchar));
        bind.add_result_column("port", LogicalTypeHandle::from(LogicalTypeId::USmallint));
        bind.add_result_column(
            "active_connections",
            LogicalTypeHandle::from(LogicalTypeId::UBigint),
        );
        Ok(QuackServerListBindData)
    }

    fn init(_: &InitInfo) -> Result<Self::InitData, Box<dyn std::error::Error>> {
        Ok(QuackServeDoneData {
            done: std::sync::atomic::AtomicBool::new(false),
        })
    }

    fn func(
        func: &TableFunctionInfo<Self>,
        output: &mut DataChunkHandle,
    ) -> Result<(), Box<dyn std::error::Error>> {
        use std::sync::atomic::Ordering;
        let init_data = func.get_init_data();
        if init_data.done.swap(true, Ordering::Relaxed) {
            output.set_len(0);
            return Ok(());
        }

        let snapshots: Vec<(String, String, String, u16, u64)> = {
            let servers = SERVERS.lock().unwrap();
            servers
                .values()
                .map(|s| {
                    let u = &s.state.uri;
                    (
                        u.uri.clone(),
                        u.http.clone(),
                        u.host.clone(),
                        u.port,
                        s.state.connection_count() as u64,
                    )
                })
                .collect()
        };

        let row_count = snapshots.len();
        let col0 = output.flat_vector(0);
        let col1 = output.flat_vector(1);
        let col2 = output.flat_vector(2);
        let mut col3 = output.flat_vector(3);
        let mut col4 = output.flat_vector(4);

        for (i, (listen_uri, listen_url, host, port, conns)) in snapshots.iter().enumerate() {
            col0.insert(i, listen_uri.as_str());
            col1.insert(i, listen_url.as_str());
            col2.insert(i, host.as_str());
            unsafe {
                col3.as_mut_slice::<u16>()[i] = *port;
                col4.as_mut_slice::<u64>()[i] = *conns;
            }
        }
        output.set_len(row_count);
        Ok(())
    }

    fn parameters() -> Option<Vec<LogicalTypeHandle>> {
        Some(vec![])
    }
}

// ══════════════════════════════════════════════════════════════
// 扩展入口点（手动实现，不使用 duckdb_entrypoint_c_api 宏）
// 预创建连接池，避免跨线程 duckdb_connect 问题
// ══════════════════════════════════════════════════════════════

/// # Safety
///
/// Internal entrypoint
pub unsafe fn quack_init_c_api_internal(
    info: duckdb::ffi::duckdb_extension_info,
    access: *const duckdb::ffi::duckdb_extension_access,
) -> Result<bool, Box<dyn std::error::Error>> {
    // 初始化 API
    let have_api = unsafe { duckdb::ffi::duckdb_rs_extension_api_init(info, access, "v1.0.0")? };
    if !have_api {
        return Ok(false);
    }

    // 获取 duckdb_database 指针
    let get_database = unsafe { (*access).get_database }
        .ok_or("get_database function pointer is null")?;
    let db_ptr = unsafe { get_database(info) };
    if db_ptr.is_null() {
        return Ok(false);
    }
    let db: duckdb::ffi::duckdb_database = unsafe { *db_ptr };

    // 预创建 duckdb_connection 池（在主线程中调用 duckdb_connect，避免跨线程限制）
    {
        let mut pool = CONN_POOL.lock().unwrap();
        for _ in 0..16 {
            let mut conn: duckdb::ffi::duckdb_connection = std::ptr::null_mut();
            let rc = unsafe { duckdb::ffi::duckdb_connect(db, &mut conn) };
            if rc == duckdb::ffi::DuckDBSuccess && !conn.is_null() {
                pool.push(conn as usize);
            } else {
                break;
            }
        }
    }

    // 用 open_from_raw 创建主 Connection 来注册表函数
    let con = unsafe { Connection::open_from_raw(db.cast())? };

    // quack_query(uri VARCHAR, sql VARCHAR)
    con.register_table_function::<scan::QuackQueryVTab>("quack_query")?;

    // quack_serve([uri := 'quack:localhost']) 具名参数可选
    con.register_table_function::<QuackServeVTab>("quack_serve")?;

    // quack_stop(uri VARCHAR)
    con.register_table_function::<QuackStopVTab>("quack_stop")?;

    // quack_server_list()
    con.register_table_function::<QuackServerListVTab>("quack_server_list")?;

    // quack_attach(uri VARCHAR, [alias VARCHAR])
    con.register_table_function::<attach::QuackAttachVTab>("quack_attach")?;

    // quack_detach(alias VARCHAR)
    con.register_table_function::<attach::QuackDetachVTab>("quack_detach")?;

    // 注册 C++ StorageExtension: 使 ATTACH 'quack:...' AS alias 语法生效
    // db 是 duckdb_database 指针，底层是 DuckDB* 类
    {
        let ext_name = std::ffi::CString::new("quack").map_err(|e| format!("{}", e))?;
        let rc = unsafe { crate::ffi::quack_cpp_register_storage_ext(db as *mut std::ffi::c_void, ext_name.as_ptr()) };
        if rc != 0 {
            eprintln!("Warning: failed to register quack StorageExtension (rc={}), ATTACH syntax will not work", rc);
        }
    }

    Ok(true)
}

/// # Safety
///
/// Entrypoint that will be called by DuckDB
#[unsafe(no_mangle)]
pub unsafe extern "C" fn quack_init_c_api(
    info: duckdb::ffi::duckdb_extension_info,
    access: *const duckdb::ffi::duckdb_extension_access,
) -> bool {
    unsafe {
        let init_result = quack_init_c_api_internal(info, access);
        match init_result {
            Ok(v) => v,
            Err(x) => {
                if let Some(set_error_fn) = (*access).set_error {
                    let error_c_string = std::ffi::CString::new(x.to_string());
                    match error_c_string {
                        Ok(e) => {
                            set_error_fn(info, e.as_ptr());
                        }
                        Err(_) => {
                            let msg = c"Extension initialization failed";
                            set_error_fn(info, msg.as_ptr());
                        }
                    }
                }
                false
            }
        }
    }
}

