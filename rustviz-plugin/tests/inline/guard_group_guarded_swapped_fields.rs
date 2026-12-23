enum E { A(String,String), B(String,String) }
fn f(v: E) {
    match v {
        E::A(x, _) | E::B(_, x) if x.is_empty() => drop(x),
        E::A(a,b) | E::B(b,a) => drop((a,b)),
    }
}
