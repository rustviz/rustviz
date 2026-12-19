enum E {
    A(String, String),
    B(String),
}
fn take(e: E) {
    if let E::A(first, _) = e { drop(first); }
}
fn pair(e: E) {
    match e { E::A(first, _) | E::B(first) => drop(first) }
}
fn only(e: E) {
    if let E::B(first) = e { drop(first); }
}
macro_rules! private_name { () => {{ let inner = 3; inner + 1 }} }
fn private(n: usize) -> usize { let x = private_name!(); x + n }
