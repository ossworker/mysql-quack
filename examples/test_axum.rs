use std::{io::{Read, Write}, net::TcpStream, thread, time::Duration};

fn main() {
    // Start server in a background thread
    let handle = thread::spawn(|| {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let app = axum::Router::new()
                .route("/", axum::routing::get(|| async { "Hello" }));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:9494").await.unwrap();
            axum::serve(listener, app).await.unwrap();
        });
    });

    thread::sleep(Duration::from_secs(1));

    // Check if port is open
    match TcpStream::connect("127.0.0.1:9494") {
        Ok(mut stream) => {
            let mut buf = [0u8; 1024];
            stream.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
            let n = stream.read(&mut buf).unwrap();
            println!("Response: {}", String::from_utf8_lossy(&buf[..n]));
        }
        Err(e) => {
            println!("Failed to connect: {}", e);
        }
    }
}
