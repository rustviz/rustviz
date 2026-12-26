// The move comes from the definition. The argument is borrowed.
fn from_definition(mut s: String) {
    macro_rules! act { ($x:ident) => {{ $x.clear(); s }} }
    let mut s = String::new();
    let y = act!(s);
    drop(s);
    drop(y);
}

// The move comes from the argument. The free name is borrowed.
fn from_input(mut s: String) {
    macro_rules! act { ($x:ident) => {{ s.clear(); $x }} }
    let mut s = String::new();
    let y = act!(s);
    drop(y);
}
