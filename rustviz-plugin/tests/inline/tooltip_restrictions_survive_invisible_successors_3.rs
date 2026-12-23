enum Empty {}
fn f(x: Option<Empty>) {
    let mut s = String::from("hi");
    let r = &mut s;
    let t = (x, r);
    // probe
    match t { (None, _) => {} }
}
fn main(){f(None)}
