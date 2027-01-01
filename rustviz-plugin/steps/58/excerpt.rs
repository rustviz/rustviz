#![allow(unused)]

fn excerpt(c: bool, s: String) -> Option<String> {
    if c {
        let other = String::new();
    }
    let mut trash = Some(String::from("a")); // rustviz: skip
    trash = Some(String::from("b"));
    Some(s)
}

fn included(c: bool, text: String) {
    let p = Some(text); // rustviz: skip
    if c {
        let q = p;
    }
}
