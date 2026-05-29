use std::sync::Arc;
use quack::server::{HttpQuackServer, QuackServerState};
use quack::uri::QuackUri;

fn main() {
    let uri = QuackUri::new("quack:localhost").unwrap();
    let token = "test_token";
    
    println!("Starting server...");
    let server = HttpQuackServer::new(uri.clone(), token.to_string(), ":memory:".to_string());
    
    match server {
        Ok(s) => {
            println!("Server started on {}", uri.http);
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
        Err(e) => {
            eprintln!("Failed to start server: {}", e);
        }
    }
}
