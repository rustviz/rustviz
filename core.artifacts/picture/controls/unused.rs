fn in_pattern(mut s: String) {
    let ref mut a = s;
    let b = &mut s;
    b.clear();
}

fn as_value(mut s: String) {
    let a = &mut s;
    let b = &mut s;
    b.clear();
}

fn pending(mut s: String) {
    let ref a = s;
    println!("{a}");
    s.clear();
}

fn main() {}
