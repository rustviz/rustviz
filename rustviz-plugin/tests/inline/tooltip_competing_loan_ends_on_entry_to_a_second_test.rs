fn longest<'a>(a: &'a String, b: &'a String) -> &'a String {
    if a.len() > b.len() { a } else { b }
}
fn f(s: String, o: Option<String>) {
    match o {
        Some(ref x) if x.len() > 1 => (),
        Some(_) => {
            let r = longest(&s, &s);
            if s.len() > 1 {
                let c = || r.len();
                let moved = s;
            } else if s.len() > 1 {
                let moved = || drop(s);
            } else {
                let r3 = &s;
                println!("{}", r3);
            }
        }
        None => (),
    }
}
