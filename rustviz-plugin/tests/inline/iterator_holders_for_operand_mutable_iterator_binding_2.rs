fn f(xs: &[i32]) {
    let mut it = xs.iter();
    for y in &mut it { println!("{y}"); }
    let _ = it.next();
}
