fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let v = loop {
        if a && b { break if a || !b { x } else { y }; }
        return;
    };
    drop(v);
}
