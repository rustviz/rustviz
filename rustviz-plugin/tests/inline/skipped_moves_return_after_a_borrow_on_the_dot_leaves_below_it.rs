fn run(x: String, y: String, b: bool) {
    let v = loop {
        if x.len() > 1 { break if b { x } else { y }; }
        return;
    };
    drop(v);
}
