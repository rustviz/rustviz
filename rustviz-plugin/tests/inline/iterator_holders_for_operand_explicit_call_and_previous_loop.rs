fn f(xs: &[i32]) {
    let it = xs.iter();
    let mut consumer = it.into_iter();
    let _ = consumer.next();
}
