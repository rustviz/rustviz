#![allow(unused)]

fn some(n: Option<String>, mut s: String, t: String) {
    s = if let Some(_) = n { s } else { t };
}

fn empty(n: Option<String>, mut s: String, t: String) {
    s = if let None = n { t } else { s };
}

fn choose(n: Option<String>, s: String, t: String) -> String {
    match n {
        Some(_) => s,
        None => t,
    }
}

fn read(n: Option<String>) {
    if let Some(text) = n {}
}
