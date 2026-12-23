#[derive(Debug)]
struct Connection {
    host: String,
    tries: u32,
}

fn connect(host: &str, tries: u32) -> Option<Connection> {
    if tries < 2 { None } else { Some(Connection { host: host.to_string(), tries }) }
}

fn open(host: String) -> Result<Connection, String> {
    let mut tries = 0;
    let connection = loop {
        if let Some(c) = connect(&host, tries) {
            break c;
        }
        tries += 1;
        if tries > 5 {
            return Err(format!("{host} doesn't answer"));
        }
    };
    println!("after {} tries", connection.tries);
    Ok(connection)
}

fn main() {
    let hosts = [String::from("a.example"), String::from("b.example")];
    for host in hosts {
        let Ok(connection) = open(host) else {
            continue;
        };
        let Connection { host, .. } = connection;
        println!("{host}");
    }
}
