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

fn two_left_arrows() {
    let view;
    let mut price = 3;
    view = &price;
    let last = view;
    price = 4;
}

fn renamed(name: i32) -> i32 {
    let name = 2;
    return name;
}
