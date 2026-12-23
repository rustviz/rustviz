fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) {
    let z = 'out: {
        if a != b { break 'out Some(if a == b { x } else { y }); }
        None
    };
    drop(z);
}
