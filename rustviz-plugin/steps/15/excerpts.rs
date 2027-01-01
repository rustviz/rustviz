#![allow(unused)]

/// The helper takes ownership.
#[doc = "including ] and ["]
#[allow(
    dead_code
)]
fn take(s: String) { // rustviz : hide implementation
    fn nested() {}
}

#[derive(Debug)]
struct Extra(String); // rustviz:hide

#[derive(Clone)]
struct Ticket;
impl Copy for Ticket {} // rustviz: hide

fn ferry(s: String) -> String { s }
fn trip(s: String) {
    take(ferry( // rustviz: hide
        s
    ));
}
fn copy(t: Ticket) {
    let u = t;
}

fn make() -> i32 { 1 }
fn shadow() {
    fn make() -> String { String::from("a") } // rustviz: hide
    let mark = make();
}

fn stays() {
} fn beside() {} // rustviz: hide

fn crossed() {} /* before
*/ fn stays_too() {} // rustviz: hide

fn prefix() { // rustviz: skip
    fn child(x: String) { take(x); }
}

fn words() {
    let title = String::from("// rustviz: skip"); // rustviz: ski
    /* // rustviz: hide */
    // rustviz: skip
    take(title);
}
