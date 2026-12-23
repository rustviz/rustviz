fn compare(_: &String, _: &mut String) {}
fn main() {
    compare(&String::from("a"), &mut String::from("b"));
}
