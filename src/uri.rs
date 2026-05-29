/// QuackUri — 解析 quack:host:port 格式的 URI
/// 对应 C++ 的 QuackUri (quack_uri.cpp)
#[derive(Clone, Debug, PartialEq)]
pub struct QuackUri {
    pub ssl: bool,
    pub ipv6: bool,
    pub host: String,
    pub port: u16,
    /// http:// 或 https:// URL，如 https://localhost:9494
    pub http: String,
    /// 原始 URI，如 quack:localhost:9494
    pub uri: String,
    /// 从查询字符串中解析出的 token，如 ?token=xxx
    pub token: Option<String>,
}

impl QuackUri {
    pub const DEFAULT_PORT: u16 = 9494;

    pub fn new(uri: &str) -> Result<Self, String> {
        Self::with_ssl(uri, true)
    }

    pub fn with_ssl(uri: &str, ssl: bool) -> Result<Self, String> {
        let uri = uri.trim().to_string();

        // 去掉 quack:// 或 quack: 前缀
        let remainder = if let Some(stripped) = uri.strip_prefix("quack://") {
            stripped.to_string()
        } else if let Some(stripped) = uri.strip_prefix("quack:") {
            stripped.to_string()
        } else {
            return Err("Invalid DuckDB Quack RPC URI, needs to start with 'quack:'".to_string());
        };

        if remainder.is_empty() {
            return Err("Missing hostname".to_string());
        }

        // 分割查询字符串（如 ?token=xxx）
        let (remainder, token) = if let Some(qpos) = remainder.find('?') {
            let query = remainder[qpos + 1..].to_string();
            let mut token = None;
            for param in query.split('&') {
                if let Some(eq_pos) = param.find('=') {
                    let key = &param[..eq_pos];
                    let val = &param[eq_pos + 1..];
                    if key == "token" {
                        token = Some(val.to_string());
                    }
                }
            }
            (remainder[..qpos].to_string(), token)
        } else {
            (remainder, None)
        };

        let mut port = Self::DEFAULT_PORT;
        let mut ipv6 = false;
        let host;

        if remainder.starts_with('[') {
            // IPv6: quack:[::1]:1234
            ipv6 = true;
            let end = remainder
                .find(']')
                .ok_or_else(|| "Invalid IPv6 URL, missing ']'".to_string())?;
            let h = &remainder[1..end];
            if h.is_empty() {
                return Err("Missing IPv6 Address".to_string());
            }
            let after = &remainder[end + 1..];
            if let Some(p) = after.strip_prefix(':') {
                port = p
                    .parse::<u16>()
                    .map_err(|_| "Invalid Port".to_string())?;
                if port == 0 {
                    return Err("Invalid Port".to_string());
                }
            }
            host = h.to_string();
        } else if let Some(colon) = remainder.find(':') {
            // host:port
            let port_str = &remainder[colon + 1..];
            if port_str.is_empty() {
                return Err("Invalid Port".to_string());
            }
            port = port_str
                .parse::<u16>()
                .map_err(|_| "Invalid Port".to_string())?;
            if port == 0 {
                return Err("Invalid Port".to_string());
            }
            host = remainder[..colon].to_string();
        } else {
            host = remainder;
        }

        let http = if ipv6 {
            format!("http{}://[{}]:{}", if ssl { "s" } else { "" }, host, port)
        } else {
            format!("http{}://{}:{}", if ssl { "s" } else { "" }, host, port)
        };

        Ok(QuackUri {
            ssl,
            ipv6,
            host,
            port,
            http,
            uri,
            token,
        })
    }

    /// 标准形式: quack:<host>:<port>
    pub fn canonical_uri(&self) -> String {
        format!("quack:{}:{}", self.host, self.port)
    }

    pub fn is_local(&self) -> bool {
        let h = self.host.to_lowercase();
        h == "localhost" || h == "127.0.0.1" || h == "::1"
    }
}

impl Default for QuackUri {
    fn default() -> Self {
        Self::new("quack:localhost").unwrap()
    }
}
