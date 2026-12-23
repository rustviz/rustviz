fn run(choose: bool, left: bool, x: String, y: String) {
    let v = loop {
        if choose { break if left { x } else { y }; }
        return;
    };
    drop(v);
}
