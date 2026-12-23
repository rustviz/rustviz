fn run(a: bool, b: bool, x: Result<String,String>, y: Result<String,String>) {
    let v = loop {
        if a && b { break if a || !b { x } else { y }; }
        return;
    };
    drop(v);
}
