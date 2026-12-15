fn main() {
    let first = String::from("a");
    let second = String::from("abcd");
    let check = second.len() > 2;
    let chosen = if check { &first } else { &second };
    assert!(std::ptr::eq(chosen, &first));
}
