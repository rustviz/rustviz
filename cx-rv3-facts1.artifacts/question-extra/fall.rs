fn run(v: &[String]) {
    let Some(x) = v.first() else { return };
    if let Some(y) = v.first() && v.len() > 1 {
        if x.is_empty() { return; }
        println!("{}", y);
    } else {
        if v.len() > 1 { println!("{}", x); }
    }
}
fn main() {}
