fn reset(mut src: Box<Box<(String, String)>>, other: Box<Box<(String, String)>>) -> String {
    let out = src.1;
    src = other;
    out
}
