macro_rules! two {
    ($one:expr,$two:expr) => {{
        let a = $one;
        *a = 11;
        let b = $two;
        *b = 22;
    }};
}
pub fn check(p: &mut Option<u8>, q: &mut Option<u8>) {
    two!(p.as_mut().unwrap(),q.as_mut().unwrap());
}
pub fn again(p: &mut Option<u8>) {
    two!(p.as_mut().unwrap(),p.as_mut().unwrap());
}
