fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let z = 'out: {
        if a { break 'out Some(if b { x } else { y }); }
        None
    };
    drop(z);
}
