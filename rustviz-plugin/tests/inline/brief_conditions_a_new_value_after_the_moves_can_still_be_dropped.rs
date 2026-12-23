fn f(mut r: Result<String, String>, refill: bool) -> String {
    let old = match r {
        Ok(_) => r.unwrap(),
        Err(e) => e,
    };
    if refill {
        r = Err(String::from("new"));
    }
    old
}
