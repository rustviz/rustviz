fn main() {
    let t = (String::from("a"), String::from("b"), 3);
    let k = std::env::args().count();
    if k > 1 {
        drop(t.0);
    } else if k > 2 {
        drop(t.1);
    }
    let _r = &t.2; let _c = t.2;
}
