fn f(mut o: Option<i32>) {
    let mut spare = 1;
    let x = o.as_mut().unwrap_or(&mut spare);
    *x = 5;
    println!("{o:?} {spare}");
}
