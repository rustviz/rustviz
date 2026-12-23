fn longest<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() { a } else { b }
}
fn use_later(s: String, t: String) {
    let r = longest(&s, &t);
    match r.as_str() {
        "a" | "b" => {}
        _ => {}
    }
    println!("{}", r);
}
