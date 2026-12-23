struct Count { n: u32 }
fn touch(a: &mut Count, b: &Count) {
    a.n += b.n;
    println!("{}", b.n);
}
fn other(a: &mut Count) {
    a.n += 1;
}
