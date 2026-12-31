#![allow(unused)]

fn keep() {
    let x = 1; // rustviz: skip
    let mut y = 2;
    let source = &x; // rustviz: skip
    let target = &mut y; // rustviz: skip
    *target = *source;
}

fn omit(n: i32) {
    let x = 1; // rustviz: skip
    let mut y = 2; // rustviz: skip
    let source = &x; // rustviz: skip
    let target = &mut y; // rustviz: skip
    *target = *source;
    let saved = n;
}
