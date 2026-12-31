#![allow(unused)]

fn first() {} fn second() {} // rustviz: skip

fn private() {
    let secret = 1; // rustviz: skip
}

fn intact() {} fn helper() {} // rustviz: hide

fn outer() { // rustviz: hide
    fn nested() {}
}

fn end(x: i32) -> i32 { x }

fn remark(x: i32) -> i32 {
    // rustviz: skip
    x
}
fn expression(mut x: i32) {
    x = 1; // rustviz: skip
}
fn one_line() { let x = 1; } // rustviz: skip
