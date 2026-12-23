fn run(a: bool, b: bool, x: String, y: String) {
    let v = loop {
        if !b { break if b && !a { x } else { y }; }
        return;
    };
    drop(v);
}
