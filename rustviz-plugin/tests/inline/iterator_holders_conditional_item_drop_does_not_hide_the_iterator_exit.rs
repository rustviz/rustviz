fn at_break(v: Vec<i32>) {
    for x in v {
        let k = String::from("a");
        if x > 1 {
            if x > 2 {
                drop(k);
            }
            break;
        }
        println!("{}", k);
    }
}
