macro_rules! bind {
    ($p:expr) => {{
        let holder: &mut u8 = $p;
        *holder = 7;
    }};
}
pub fn expansion(p: &mut Option<u8>) {
    bind!(p.as_mut().unwrap());
}
