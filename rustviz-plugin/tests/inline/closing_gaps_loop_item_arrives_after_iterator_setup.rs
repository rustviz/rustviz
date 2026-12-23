fn run(a: bool, b: bool, x: String, y: String) {
    let z = 'out: {
        if b || a { break 'out Some(if a || !b { x } else { y }); }
        None
    };
    drop(z);
}
