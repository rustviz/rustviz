#![allow(unused)]

fn early(s: String) -> String {
    return s;
    String::new()
}

fn nested(s: String) -> String {
    { return s }
}

fn bare() {
    return
}

fn last(s: String) -> String {
    return s
}
