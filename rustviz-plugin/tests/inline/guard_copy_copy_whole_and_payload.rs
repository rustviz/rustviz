fn at_bindings(o: Option<i32>) {
    if let whole @ Some(n) = o {
        println!("{:?} {}", whole, n);
    }
    match o {
        v @ Some(k) if k > 2 => println!("{:?} {}", v, k),
        _ => {}
    }
}
