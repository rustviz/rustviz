struct Pair { a: String, b: String }
fn f(p: Pair, mut n: usize) {
    let r = &p.a;
    while n < 3 {
        n += 1;
        let count = r.len();
        if n > 0 {
            println!("{r} {count}");
            break;
        }
    }
}
