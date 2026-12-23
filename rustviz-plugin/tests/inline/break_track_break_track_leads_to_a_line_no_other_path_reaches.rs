fn only_way(limit: usize) {
    let k = 3;
    let mut i = 0;
    loop {
        if i > limit {
            println!("{}", k);
            break;
        }
        println!("{} {}", i, k);
        i += 1;
    }
    println!("done");
}
