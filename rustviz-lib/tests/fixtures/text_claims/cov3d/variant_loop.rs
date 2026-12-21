fn main() {
    let mut seen = Vec::new();
    for filled in [false, true] {
        let item = if filled { Some(String::from("x")) } else { None };
        seen.push(item.is_some());
    }
    assert_eq!(seen, [false, true]);
}
