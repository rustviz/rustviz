fn run(a: bool, b: bool, x: String, y: String) {
    let z = 'out: {
        if b || a { break 'out Some(if b && !a { x } else { y }); }
        None
    };
    drop(z);
}
