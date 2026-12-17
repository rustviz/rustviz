fn take(s: String) -> bool { s.is_empty() }
fn f(c: bool) {
    let s = String::from("a");
    let r = c && {
        take(s)
    };
    println!("{}", r);
}
fn main() { f(true); }
