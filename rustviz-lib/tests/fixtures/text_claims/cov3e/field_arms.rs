struct Pair {
    lo: String,
    hi: String,
}
fn pick(first: bool) {
    let mut pair = Pair {
        lo: String::from("0"),
        hi: String::from("1"),
    };
    let r = &mut pair;
    let x = if first { &mut r.lo } else { &mut r.hi };
    *x = String::from("2");
    assert_eq!(pair.lo, if first { "2" } else { "0" });
    assert_eq!(pair.hi, if first { "1" } else { "2" });
    let mut flag = first;
    let r = &mut flag;
    *r = true;
    assert!(flag);
}
fn main() {
    pick(true);
    pick(false);
}
