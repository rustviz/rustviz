fn run(flag: bool) {
    let v = if flag {
        Some(String::from("one"))
    } else {
        None
    };
    assert_eq!(flag, v.is_some());
}
fn main() {
    run(true);
    run(false);
}
