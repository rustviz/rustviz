fn make() -> Option<String> { Some(String::from("a")) }
fn check(o: Option<String>) -> usize {
    if o.is_none() { return 0 }
    let n = match make().as_deref() { Some(x) => x.len(), None => 0 };
    n
}
fn main() {let _ = check(None);}
