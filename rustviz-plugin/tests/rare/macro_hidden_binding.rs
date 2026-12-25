// The helper binding in the definition isn't a name in scope at the call.
// "s moves ..." into temporary storage. The String is dropped inside
// the expansion. No instruction should tell us how to reassign helper.
macro_rules! measure {
    ($value:expr) => {{
        let helper = $value;
        helper.len()
    }};
}
fn main() {
    let s = String::from("hello");
    let n = measure!(s);
    assert!(n > 0);
}
