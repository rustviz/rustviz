enum State {
    Draft(String),
    Sent { text: String, to: String },
    Empty,
}

struct Mail {
    state: State,
}

impl Mail {
    fn send(&mut self, to: &str) {
        let old = std::mem::replace(&mut self.state, State::Empty);
        self.state = match old {
            State::Draft(text) => State::Sent { text, to: to.to_string() },
            other => other,
        };
    }
}

fn main() {
    let mut mail = Mail { state: State::Draft(String::from("hi")) };
    mail.send("Bo");
    match &mail.state {
        State::Draft(text) => println!("draft {text}"),
        State::Sent { text, to } => println!("{text} to {to}"),
        State::Empty => println!("empty"),
    }
}
