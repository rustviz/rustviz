pub fn check(p: &Option<String>, q: &Option<String>) {
    if let Some(x) = p.as_ref() && let Some(y) = q.as_ref() {
        println!("{x} {y}");
    }
}
