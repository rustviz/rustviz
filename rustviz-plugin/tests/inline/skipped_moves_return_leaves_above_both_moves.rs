fn run(a: bool, b: bool, x: String, y: String) {
    let v = loop {
        if a { break if b { x } else { y }; }
        return;
    };
    drop(v);
}
