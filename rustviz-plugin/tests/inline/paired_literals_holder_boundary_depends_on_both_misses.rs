fn use_again(mut s: String) {
    let r = &s;
    match r.as_str() {
        "one" | "two" => { let n = r.len(); }
        _ => s.push_str("changed"),
    }
}
