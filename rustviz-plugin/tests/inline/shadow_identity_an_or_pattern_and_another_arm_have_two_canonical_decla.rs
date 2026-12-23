fn f(x: String, a: Result<String, String>, b: Option<String>) {
    match a {
        Ok(x) | Err(x) => {
            drop(x);
        }
    }
    if let Some(mut x) = b {
        x.clear();
    }
    drop(x);
}
