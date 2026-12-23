fn f(xs: &[i32]) {
    let it = xs.iter();
    for y in it.into_iter() { println!("{y}"); }
}
