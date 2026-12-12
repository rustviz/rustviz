fn label() -> String {
    String::from("l")
}
fn check(mut n: i32) {
    while label().len() > 0 && n > 0 {
        n -= 1;
    }
}
fn main() {
    check(2);
}
