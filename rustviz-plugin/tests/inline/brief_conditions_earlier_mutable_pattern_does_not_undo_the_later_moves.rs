fn f(mut r: Result<String, String>) -> String {
    match r {
        Ok(ref mut a) => {
            a.clear();
            r.unwrap()
        }
        Err(b) => b
    }
}
