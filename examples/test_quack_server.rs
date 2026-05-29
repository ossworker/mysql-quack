use std::sync::Arc;

fn main() {
    // Test if HttpQuackServer can start
    let uri = quack::uri::QuackUri::new("quack:localhost").unwrap();
    let token = "test_token";
    
    println!("Starting HttpQuackServer...");
    match quack::server::HttpQuackServer::new(uri.clone(), token.to_string(), ":memory:".to_string()) {
        Ok(server) => {
            println!("Server started on {}", uri.http);
            std::thread::sleep(std::time::Duration::from_secs(2));
            
            // Check if port is open
            match std::net::TcpStream::connect("127.0.0.1:9494") {
                Ok(_) => println!("Port is open!"),
                Err(e) => println!("Port is NOT open: {}", e),
            }
            
            std::thread::sleep(std::time::Duration::from_secs(30));
        }
        Err(e) => {
            eprintln!("Failed to start server: {}", e);
        }
    }
}
