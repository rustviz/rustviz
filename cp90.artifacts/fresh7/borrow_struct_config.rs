struct Config<'a> {
    name: &'a str,
    port: u16,
}

impl<'a> Config<'a> {
    fn from_line(line: &'a str) -> Result<Config<'a>, String> {
        let Some((name, port)) = line.split_once(':') else {
            return Err(String::from("missing ':'"));
        };
        match port.parse() {
            Ok(port) => Ok(Config { name, port }),
            Err(_) => Err(format!("bad port: {}", port)),
        }
    }
}

fn main() {
    let line = String::from("localhost:8080");
    let config = Config::from_line(&line);
    match config {
        Ok(config) => println!("{} on port {}", config.name, config.port),
        Err(e) => println!("Error: {}", e),
    }
    println!("Read from '{}'", line);
}
