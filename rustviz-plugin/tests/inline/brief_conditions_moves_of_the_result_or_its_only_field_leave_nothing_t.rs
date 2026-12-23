fn f(r: Result<String, String>) -> String {
    match r {
        Ok(_) => r.unwrap(),
        Err(e) => e,
    }
}
