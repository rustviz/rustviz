fn id(x: &i32) -> &i32 {
    x
}
fn check(flag: bool) {
    let a = 1;
    let b = 2;
    let choice = if flag { &a } else { &b };
    let answer = id(choice);
    assert_eq!(*answer, if flag { 1 } else { 2 });
    let other = if flag { id(&a) } else { id(&b) };
    assert_eq!(*other, *answer);
}
fn main() {
    check(true);
    check(false);
}
