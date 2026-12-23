enum Connection {
    Disconnected,
    Connecting(u32),
    Connected(String),
}

impl Connection {
    fn step(&mut self) {
        match self {
            Connection::Disconnected => *self = Connection::Connecting(1),
            Connection::Connecting(tries) => {
                if *tries < 3 {
                    *tries += 1;
                } else {
                    *self = Connection::Connected(String::from("session-1"));
                }
            }
            Connection::Connected(session) => session.push('!'),
        }
    }
}

fn main() {
    let mut connection = Connection::Disconnected;
    for _ in 0..5 {
        connection.step();
    }

    match connection {
        Connection::Connected(session) => println!("Connected as {}", session),
        Connection::Connecting(tries) => println!("Still trying, {} so far", tries),
        Connection::Disconnected => println!("Not connected"),
    }
}
