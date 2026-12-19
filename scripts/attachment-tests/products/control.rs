fn make() -> String { "fresh".to_owned() }
fn f(t: (String, String), flag: bool) {
    let field = t.1;
    let local = (make(), field);
    let v = if flag { local.0 } else { local.1 };
    drop(v);
}
fn main() {
    f((make(), make()), true);
}
