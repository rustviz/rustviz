#![allow(unused)]

fn caption(s: &String) -> &'static str {
    "welcome"
}

fn sign(s: String, ready: bool) {
    let text = caption(&s);
    let owned = s;
    if ready {
        println!("{text}");
    }
}
