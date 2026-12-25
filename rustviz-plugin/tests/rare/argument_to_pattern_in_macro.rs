macro_rules! check {
    ($x:expr, $p:pat) => {
        assert!(if let $p = $x { true } else { false });
    };
}
pub fn f(x: Option<i32>) -> Option<i32> {
    check!(x, Some(4));
    x
}
