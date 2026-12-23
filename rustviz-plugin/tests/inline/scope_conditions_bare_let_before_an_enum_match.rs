enum Auth {
    Token(String),
    Guest,
    Banned,
}

fn session_user(auth: Auth) -> Option<String> {
    let user;
    match auth {
        Auth::Token(tok) => user = tok,
        Auth::Guest => user = String::from("anon"),
        Auth::Banned => return None,
    }
    Some(user)
}
