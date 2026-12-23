fn show(_r: &String) {}
fn main() {
    let x = Some(String::from("a"));
    let y = Some(2);
    if let Some(b) = y && let Some(a) = &x {
        show(a);
        drop(b);
    }
}
