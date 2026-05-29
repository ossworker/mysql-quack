/// QuackClient — 对应 C++ quack_client.cpp
///
/// 通过 HTTP 与 QuackServer 通信
use std::sync::Arc;

use crate::{
    message::{self, LogicalTypeId, QuackMessage},
    uri::QuackUri,
};

pub struct QuackClient {
    pub uri: QuackUri,
    agent: ureq::Agent,
}

impl QuackClient {
    pub fn new(uri: QuackUri) -> Self {
        let agent = ureq::Agent::new_with_defaults();
        Self { uri, agent }
    }

    pub fn request(&self, msg: &QuackMessage) -> Result<QuackMessage, String> {
        self.request_with_types(msg, &[])
    }

    pub fn request_with_types(
        &self,
        msg: &QuackMessage,
        col_types: &[LogicalTypeId],
    ) -> Result<QuackMessage, String> {
        let body = message::encode_message(msg);
        let url = format!("{}/quack", self.uri.http);

        let mut resp = self
            .agent
            .post(&url)
            .header("Content-Type", "application/vnd.duckdb")
            .send(&body)
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("HTTP error: {}", resp.status()));
        }

        let bytes = resp
            .body_mut()
            .read_to_vec()
            .map_err(|e| e.to_string())?;

        let response_msg = message::decode_message_with_types(&bytes, col_types)
            .map_err(|e| format!("Failed to decode response: {}", e))?;

        if let QuackMessage::Error(ref e) = response_msg {
            return Err(e.message.clone());
        }

        Ok(response_msg)
    }
}

// ── 连接包装（QuackClientConnection）────────────────────────

pub struct QuackClientConnection {
    pub uri: QuackUri,
    pub connection_id: String,
    /// 缓存的客户端实例（可复用）
    cached_clients: std::sync::Mutex<Vec<QuackClient>>,
    max_cached: usize,
}

impl QuackClientConnection {
    pub fn new(uri: QuackUri, connection_id: String) -> Arc<Self> {
        Arc::new(Self {
            uri,
            connection_id,
            cached_clients: std::sync::Mutex::new(Vec::new()),
            max_cached: 1,
        })
    }

    pub fn get_client(&self) -> QuackClient {
        let mut lock = self.cached_clients.lock().unwrap();
        if let Some(c) = lock.pop() {
            c
        } else {
            QuackClient::new(self.uri.clone())
        }
    }

    pub fn return_client(&self, client: QuackClient) {
        let mut lock = self.cached_clients.lock().unwrap();
        if lock.len() < self.max_cached {
            lock.push(client);
        }
    }

    /// 简便包装：发送请求
    pub fn request(&self, msg: &QuackMessage) -> Result<QuackMessage, String> {
        let client = self.get_client();
        let result = client.request(msg);
        self.return_client(client);
        result
    }

    pub fn request_with_types(
        &self,
        msg: &QuackMessage,
        col_types: &[LogicalTypeId],
    ) -> Result<QuackMessage, String> {
        let client = self.get_client();
        let result = client.request_with_types(msg, col_types);
        self.return_client(client);
        result
    }
}

impl Drop for QuackClientConnection {
    fn drop(&mut self) {
        // 发送 DISCONNECT
        if !self.connection_id.is_empty() {
            if let Ok(mut lock) = self.cached_clients.lock() {
                if let Some(client) = lock.pop() {
                    let disconnect = message::make_disconnect(&self.connection_id);
                    let _ = client.request(&disconnect);
                }
            }
        }
    }
}

// ── 连接工厂 ──────────────────────────────────────────────────

/// 连接到服务器，返回一个已认证的 QuackClientConnection
pub fn connect_to_server(uri: &QuackUri, token: &str) -> Result<Arc<QuackClientConnection>, String> {
    let client = QuackClient::new(uri.clone());
    let req = message::make_connection_request(token);
    let resp = client
        .request(&req)
        .map_err(|e| format!("Connection failed: {}", e))?;

    let connection_id = match resp {
        QuackMessage::ConnectionResponse(r) => r.connection_id,
        _ => return Err("Unexpected response to CONNECTION_REQUEST".to_string()),
    };

    let conn = QuackClientConnection::new(uri.clone(), connection_id);
    // 将初始 client 放入缓存
    conn.return_client(client);
    Ok(conn)
}
