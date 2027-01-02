#![allow(unused)]

fn higher(x: &i32, y: &i32) -> bool {
    x > y
}

fn same(x: &i32, y: &i32) -> bool {
    x == y
}

fn within(x: &i32, y: &i32, z: &i32) -> bool {
    x > y && x < z
}

fn either(x: &i32, y: &i32) -> bool {
    x >= y || x != y
}

fn above(x: i32, y: i32) -> bool {
    &x > &y
}

fn print_test(x: &i32, y: &i32) {
    println!("{}", x > y);
}

fn score(x: &mut i32, y: &mut i32) -> bool {
    x < y
}

fn after(mut x: i32, mut y: i32) {
    let red = &x;
    let blue = &y;
    let first = red > blue;
    x += 1;
    y += 1;
    println!("{first}");
}

fn after_both(mut x: i32, mut y: i32) {
    let red = &x;
    let blue = &y;
    if red > blue && *red > 0 {
        x += 1;
    } else {
        y += 1;
    }
}

fn tie(x: &i32) -> bool {
    x == x
}

fn teams(x: i32, y: i32, z: i32) -> bool {
    let first = &x;
    let second = &y;
    let third = &z;
    first > second && first > third
}
