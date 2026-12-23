fn run(a: bool, y: Vec<u8>) {
    let z = 'out: {
        if a { break 'out Some(y); }
        None
    };
    drop(z);
}
