// Two bounds apply to one anonymous type behind a reference.
// "v is an immutable reference." The header must keep both bounds.
fn show(v: &(impl std::fmt::Display + Clone)) {
    let _ = v.to_string();
}
fn main() {}
