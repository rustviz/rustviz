fn run(a: bool, b: bool, x: String, y: String) {
    let v = loop {
        if a && b { break if a != b { x } else { y }; }
        return;
    };
    drop(v);
}
