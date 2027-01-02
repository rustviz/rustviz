#![allow(unused)]

fn write(mut a: i32, mut b: i32, change: bool) {
    let mut p = &mut a;
    *p += if change {
        p = &mut b;
        2
    } else {
        1
    };
    println!("{a} {b}");
}

fn first_write(mut a: i32, mut b: i32, change: bool) {
    let p: &mut i32;
    *p += if change {
        p = &mut b;
        2
    } else {
        p = &mut a;
        1
    };
    println!("{a} {b}");
}
