fn f() {
    let s = String::from("a");
    match 5 {
        _ => println!("all"),
        #[allow(unreachable_patterns)]
        1 => drop(s),
    }
    println!("end");
}
