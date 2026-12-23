fn show(_s: &String) {}
fn count(_k: i32) {}
fn main() {
    let x = Some(String::from("a"));
    let y = Some(2);
    if let Some(b) = y && let Some(a) = &x {
        show(a);
        count(b);
    }
}
