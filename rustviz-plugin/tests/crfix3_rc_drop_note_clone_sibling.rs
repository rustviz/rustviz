// CR21: both arms' s are Rc<String> clones of outer: dropping one only
// decrements the count, since outer still holds the String. c's s is a
// plain String, whose drop frees it, so it gets no Rc note. The note is
// taken per (body, local) from MIR types, not by column name.
use std::rc::Rc;
fn b(cond: bool, outer: &Rc<String>) {
    if cond { let s = Rc::clone(outer); let _ = s.len(); }
    else { let s = Rc::clone(outer); let _ = s.len(); }
}
fn c() { let s = String::from("plain"); let _ = s.len(); }
fn main() { let o = Rc::new(String::from("x")); b(true, &o); c(); }
