fn f(r: Result<String, String>) -> String {
    match r {
        Ok(_) => String::new(),
        Err(e) => e,
    }
}
