// shape: cxrt1: a diverging initializer arm before the binding exists.
// Found by cxfix1 (F3 preservation); a panic arm produces no value for the binding.
pub fn demo(n: u8) -> String {
    let value = match n {
        0 => String::from("even"),
        1 => String::from("odd"),
        _ => panic!("no value"),
    };
    value
}
