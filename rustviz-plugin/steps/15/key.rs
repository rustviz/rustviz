fn hello() {}

fn next(x: i32) -> i32 {
    x + 1
}

fn move_a_box(x: i32) {
    let b = Box::new(x);
    let c = b;
    println!("{c}");
    next(x);
    next(x + 1);
    next(next(0));
    hello();
}
