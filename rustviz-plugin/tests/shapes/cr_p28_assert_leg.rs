// shape: misc: assert_eq! / assert! with a formatted message.
// Found by crtri (probes/src/p28_assert_leg.rs).
fn main() {
    let v1 = vec![1, 2];
    let r = &v1;
    assert_eq!(r.len(), 2);
    let s = String::from("a");
    assert!(s.len() > 0, "{}", s);
    println!("{}", s);
}
