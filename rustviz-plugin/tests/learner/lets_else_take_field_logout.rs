struct Session {
    user: Option<String>,
    log: Vec<String>,
}

fn logout(session: &mut Session) -> bool {
    let Some(user) = session.user.take() else {
        session.log.push(String::from("nobody"));
        return false;
    };
    session.log.push(user);
    true
}

fn main() {
    let mut session = Session { user: Some(String::from("mia")), log: Vec::new() };
    let first = logout(&mut session);
    let second = logout(&mut session);
    println!("{first} {second} {:?}", session.log);
}
