fn pick(a: Option<String>, b: Option<String>) -> String {
    let out = if let Some(x) = a {
        x
    } else if let Some(y) = b {
        y
    } else {
        return String::from("none");
    };
    out
}
fn main() { pick(None, None); }
