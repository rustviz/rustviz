fn run(a: bool, b: bool, x: Vec<u8>, y: Vec<u8>) {
    let z = if a != b { Some(if b && !a { x } else { y }) } else { None };
    drop(z);
}
