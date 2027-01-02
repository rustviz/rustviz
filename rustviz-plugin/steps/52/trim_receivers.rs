#![allow(unused)]

fn text(s: &str) -> &str {
    s.trim()
}

fn saved(s: &String) -> &str {
    s.trim()
}

fn check(mut title: String) {
    let view = title.as_str().trim();
    let n = (view.trim()).len();
    title.push('!');
}

fn lengths() {
    let n = str::len(str::trim("   first   "));
    let m = " next ".trim().len();
}
