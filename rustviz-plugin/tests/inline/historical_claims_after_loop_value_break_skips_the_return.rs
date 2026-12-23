fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) {
    let v = loop {
        if !b { break if !a { x } else { y }; }
        return;
    };
    drop(v);
}
