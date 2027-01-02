#![allow(unused)]

fn pick<'a>(x: &'a i32, y: &'a i32) -> &'a i32 {
    if *x < *y { x } else { y }
}

fn compare(mut a: i32, b: i32, same: bool) {
    let score = if same {
        pick(&a, &a)
    } else {
        pick(&a, &b)
    };
    println!("{score}");
    a = 0;
}
