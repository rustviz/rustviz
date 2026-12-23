fn send(t: String) -> Option<usize> {
    if t.len() > 3 { Some(t.len()) } else { None }
}
fn f(c: bool) -> Option<usize> {
    let s = String::from("abcd");
    if c {
        let n = send(s)?;
        return Some(n);
    }
    println!("{s}");
    None
}
fn main() {
    f(true);
}
