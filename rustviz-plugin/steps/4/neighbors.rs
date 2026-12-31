#![allow(unused)]

fn hidden() { // rustviz: hide
    let text = "<&>";
}
fn quiet(x: String) {
    x; // rustviz: skip
}
fn borrow(v: &mut String) {}
fn flow(b: bool) { if b {} }

fn visible(s:String) {
    let a = s; /* Here
    is no edit. */ let b = a;
}
fn busy(a:i32) {
    a;a;a;a;a;a;a;a;a;a;a;a;a;a;a;a;a;
}
