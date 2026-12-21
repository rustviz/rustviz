use std::hint::black_box;

pub fn nested(a: bool, b: bool) -> String {
    let original = String::from("original");
    let result;
    result = if a {
        if b {
            drop(original);
            String::from("replacement")
        } else {
            original
        }
    } else {
        black_box(&original);
        String::from("fallback")
    };
    black_box(&result);
    result
}
