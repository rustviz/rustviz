fn g(s: &String) -> Option<usize> { Some(s.len()) }
fn f() -> Option<usize> {
    let a = String::from("a");
    let n = {
        let b = String::from("b");
        g(&a)? + g(&b)?
    };
    drop(a);
    Some(n)
}
fn main() { f(); }
