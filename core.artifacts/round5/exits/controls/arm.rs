fn give(a: bool, b: bool) -> String {
    let n = if a {
        return String::new()
    } else {
        String::from("OK")
    };
    if b { return String::from("early"); }
    n
}
fn try_it(v: Option<String>, flag: bool) -> Option<String> {
    let Some(n) = v else {
        return None;
    };
    if flag { return None; }
    Some(n)
}
fn read(v: Option<String>, flag: bool) -> Option<String> {
    let n = v?;
    if flag { return None; }
    Some(n)
}
fn rest(flag: bool, v: Option<i32>) -> Option<i32> {
    let (a, b) = (1, v?);
    if flag { return Some(a); }
    Some(b)
}
