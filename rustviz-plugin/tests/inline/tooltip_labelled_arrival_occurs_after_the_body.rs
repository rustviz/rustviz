fn run(flag: bool, stop: bool) {
    let mut s = String::from("x");
    'blk: {
        if flag {
            drop(s);
        }
        if stop { break 'blk; }
        if flag {
            s = String::new();
        }
    }
}
