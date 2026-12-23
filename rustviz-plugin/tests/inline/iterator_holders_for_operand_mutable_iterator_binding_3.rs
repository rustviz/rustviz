fn f(xs: &[i32], other: &[i32], run: bool) {
    let mut it = xs.iter();
    if run {
        for x in it { println!("{x}"); }
        it = other.iter();
    }
    println!("{:?}", it.next());
}
