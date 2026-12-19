fn main() {
    let mut v = vec![String::from("a"), String::from("b")];
    let mut saved = None;
    for s in v.drain(..) {
        if s.len() == 1 && saved.is_none() {
            saved = Some(s);
            continue;
        }
        println!("{}", s);
    }
    println!("{saved:?}");
}
