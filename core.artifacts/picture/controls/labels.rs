fn revisit(x: String) {
    let first = &x;
    let x = 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = x + 1;
    let x = format!("{x}");
    drop(x);
    drop(first);
}

fn compare(x: String, a: u8, b: u8, c: u8, d: u8,
           e: u8, f: u8, g: u8, h: u8, i: u8, j: u8) {
    let y = &x;
    let x = String::new();
    drop(x);
    drop(y);
}
