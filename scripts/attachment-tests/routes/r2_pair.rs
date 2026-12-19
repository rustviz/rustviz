fn make() -> Option<String> { Some(String::from("a")) }
fn main() {
    let n = match make().as_deref() { Some(x) => x.len(), None => 0 };
    let m = match make().as_deref() { Some(y) => y.len(), None => 0 };
    println!("{} {}", n,m);
}
