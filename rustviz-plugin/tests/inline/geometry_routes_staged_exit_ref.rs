fn run(choose: bool, left: bool, x: &'static str, y: &'static str) {
    let v = loop {
        if choose { break if left { x } else { y }; }
        return;
    };
    drop(v);
}
