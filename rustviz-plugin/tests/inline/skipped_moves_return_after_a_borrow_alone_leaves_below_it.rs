fn run(x: String) {
    let n = loop {
        if x.len() > 1 { break 1; }
        return;
    };
    println!("{n} {x}");
}
