#![allow(unused)]

fn twice(mut u: ()) {
    u
    = (
        u = ());
}

fn answer() -> bool { (
    true)
}

fn negative() -> i32 {
    (
        -42
    )
}

fn last(mut x: i32) {
    let v = (x =
        x);
    x = 3; x = 4

}

fn comments(x: String) {
    let y = x; /* one
    two */ let z = y;
    /* split
       /* nested */
    */ /* another
       comment */
    let text = String::from("/*");
}
fn after(u: ()) {
    u
}
fn pick(a: i32, n: i32) {}
fn argument(a: i32, n: i32) {
    pick(
        a,
        n);
}
fn discard() {
    String::from("x")
        ;
}
fn empty() {
    let x:
        i32;
}
fn path() {
    String
        ::from("x");
}
fn unit_call() {
    pick(1, 2)
}
fn bare() {
    ()
}
