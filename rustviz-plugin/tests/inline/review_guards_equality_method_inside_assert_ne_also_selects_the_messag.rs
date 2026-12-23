fn guard(n: Result<i32, i32>) {
    match n { Ok(_) => (), Err(_) => () }
    match n {
        Ok(k) | Err(k) if k > 0 => println!("{}", k),
        _ => println!("other"),
    }
}
