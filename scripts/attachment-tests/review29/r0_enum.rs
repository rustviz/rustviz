enum E { A(String,String), B }
fn f(k: u8, e: E) {
    match k {
        0 => if let E::A(x, _) = e { drop(x) },
        _ => if let E::A(_, y) = e { drop(y) },
    }
}
fn main() { f(1, E::B); }
