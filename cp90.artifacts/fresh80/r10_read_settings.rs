struct Settings {
    host: String,
    port: u16,
}

fn parse_settings(text: &str) -> Result<Settings, String> {
    let mut parts = text.split(':');
    let host = parts.next().ok_or("no host")?.to_string();
    let port_text = parts.next().ok_or("no port")?;
    let port = port_text.parse::<u16>().map_err(|e| e.to_string())?;
    Ok(Settings { host, port })
}

fn main() {
    let line = String::from("localhost:8080");
    let settings = match parse_settings(&line) {
        Ok(settings) => settings,
        Err(message) => {
            println!("Bad line {}: {}", line, message);
            return;
        }
    };
    println!("Connecting to {} on {}", settings.host, settings.port);
}
