fn run(a: bool, b: bool, x: Option<String>, y: Option<String>) {
    let z = if a && b { Some(if a || !b { x } else { y }) } else { None };
    drop(z);
}
