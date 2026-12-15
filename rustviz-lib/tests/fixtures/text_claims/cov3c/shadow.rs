fn drop(s: String) -> String {
    s
}

fn main() {
    let x = String::from("alive");
    let y = drop(x);
    assert_eq!(y, "alive");
    std::mem::drop(y);
}
