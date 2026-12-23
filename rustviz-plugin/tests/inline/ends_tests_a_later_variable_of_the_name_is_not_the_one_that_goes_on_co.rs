fn f(mut n: i32) {
    while n > 0 {
        let q = String::from("a");
        println!("first {}", q);
        n -= 1;
    }
    let q = String::from("b");
    println!("second {}", q);
}
