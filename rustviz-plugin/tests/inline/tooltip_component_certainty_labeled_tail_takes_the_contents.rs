fn run(b: Box<String>) {
    let s = 'blk: {
        if b.len() > 2 { break 'blk String::from("rust"); }
        *b
    };
}
