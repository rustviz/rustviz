fn run(x: String, y: String, left: bool, choose: bool, gate: bool) {
    let v = if gate {
        loop {
            if choose { break if left {x} else {y}; }
            return;
        }
    } else {String::new()};
    drop(v);
}
