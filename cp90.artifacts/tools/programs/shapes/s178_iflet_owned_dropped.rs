fn use_token(token: String, limit: Option<usize>) -> bool {
    if let Some(max) = limit {
        if token.len() > max {
            drop(token);
            println!("token refused");
            return false;
        }
    }
    println!("token {token} accepted");
    true
}
