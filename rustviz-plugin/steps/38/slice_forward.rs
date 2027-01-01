#![allow(unused)]

fn see(s: &str) {}

fn read(s: &String) {
    see(s.as_str());
    String::as_str(s);
}

fn outer(mut s: String) {
    let p = &s;
    s.push_str({
        see(p.as_str());
        "done"
    });
}
