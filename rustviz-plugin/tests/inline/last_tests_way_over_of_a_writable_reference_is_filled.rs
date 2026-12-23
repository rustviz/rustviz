fn f(mut v: Vec<i32>, a: bool) {
    let r = &mut v;
    if a
        && r.len() > 3
    {
        r.push(1);
    } else {
        r.push(2);
    }
    println!("{v:?}");
}
