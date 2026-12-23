fn run(a: bool, b: bool, x: Result<String,String>, y: Result<String,String>) {
    let v = loop {
        if b || a { break if b && !a { x } else { y }; }
        return;
    };
    drop(v);
}
