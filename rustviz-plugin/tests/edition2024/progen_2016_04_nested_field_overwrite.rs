struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn mut_gen<T>(_t: &mut T) {}

fn main() {
    let s = String::from("rust");
    let mut h = Holder { r: &s, n: 1 };
    let r = &s;
    mut_gen(&mut h);
    if s.len() > 1 {
    } else if s.len() > 1 {
    } else {
        h.r = &s;
    }
}
