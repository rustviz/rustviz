fn returns(limit: usize) {
    let k = 3;
    'b: {
        if limit > 2 {
            println!("{}", k);
            break 'b;
        }
        println!("no {}", k);
        return;
    }
    println!("done");
}
