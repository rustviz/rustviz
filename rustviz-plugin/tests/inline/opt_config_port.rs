struct Server {
    host: Option<String>,
    port: Option<u16>,
}

impl Server {
    fn address(&self) -> Option<String> {
        let Some(host) = &self.host else {
            return None;
        };
        let port = self.port.unwrap_or(8080);
        Some(format!("{}:{}", host, port))
    }
}

fn main() {
    let mut server = Server { host: None, port: None };
    if server.address().is_none() {
        println!("No host yet");
    }

    server.host = Some(String::from("localhost"));
    server.port = Some(3000);
    if let Some(address) = server.address() {
        println!("Listening on {}", address);
    }
}
