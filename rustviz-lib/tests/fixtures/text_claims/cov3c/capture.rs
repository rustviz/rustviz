include!("exercise.inc");
fn main() {
    let mut v = vec![];
    let mut x = Some(String::from("owned"));
    let mut f = || {
        let old = x.take();
        exercise(old.is_some(), &mut v, old);
    };
    f();
    f();
    assert!(x.is_none());
    assert_eq!(v, [5, 5]);
}
