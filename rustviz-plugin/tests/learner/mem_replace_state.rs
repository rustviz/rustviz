use std::mem;

enum State {
    Draft(String),
    Published(String),
    Empty,
}

fn publish(state: &mut State) {
    let old = mem::replace(state, State::Empty);
    *state = match old {
        State::Draft(text) => State::Published(text),
        other => other,
    };
}

fn main() {
    let mut post = State::Draft(String::from("hello"));
    publish(&mut post);
    if let State::Published(text) = &post {
        println!("{}", text);
    }
}
