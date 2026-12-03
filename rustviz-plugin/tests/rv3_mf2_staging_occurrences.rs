#![allow(unused_assignments)]
// MF2: typed components and occurrence identity through aggregate staging
// and same-row calls. Assertions are runtime witnesses (a String's heap
// pointer survives a move), independent of the rendered text.
use std::sync::atomic::{AtomicUsize, Ordering};
static DROPS: AtomicUsize = AtomicUsize::new(0);
struct Noisy(u32);
impl Drop for Noisy {
    fn drop(&mut self) { DROPS.fetch_add(1, Ordering::SeqCst); }
}
fn make(n: u32) -> Noisy { Noisy(n) }
fn consume(pair: (String, String)) -> (*const u8, *const u8) { (pair.0.as_ptr(), pair.1.as_ptr()) }

// The match picks one arm's tuple; a and b receive that arm's components.
fn joined(n: u8, f: String, g: String, h: String, k: String) -> (*const u8, *const u8) {
    let (a, b) = match n { 0 => (f, g), _ => (h, k) };
    (a.as_ptr(), b.as_ptr())
}

// Three calls on one row: three values stored in s, two of them dropped.
fn same_row() -> u32 {
    let mut s = make(1); s = make(2); s = make(3);
    s.0
}

// The tuple built for the argument holds a and b as its fields.
fn argument(a: String, b: String) -> bool {
    let (pa, pb) = (a.as_ptr(), b.as_ptr());
    consume((a, b)) == (pa, pb)
}

// A binding that borrows a temporary: what the temporary holds.
fn temporaries(u: String) -> bool {
    let p = u.as_ptr();
    let (ref a, n) = (u, 1);
    let t = &String::from("tmp");
    a.as_ptr() == p && n == 1 && t == "tmp"
}

fn main() {
    let (f, g, h, k) = (String::from("f"), String::from("g"), String::from("h"), String::from("k"));
    let (pf, pg) = (f.as_ptr(), g.as_ptr());
    assert_eq!(joined(0, f, g, h, k), (pf, pg));
    let (f, g, h, k) = (String::from("f"), String::from("g"), String::from("h"), String::from("k"));
    let (ph, pk) = (h.as_ptr(), k.as_ptr());
    assert_eq!(joined(1, f, g, h, k), (ph, pk));
    assert_eq!(same_row(), 3);
    assert_eq!(DROPS.load(Ordering::SeqCst), 3);
    assert!(argument(String::from("a"), String::from("b")));
    assert!(temporaries(String::from("u")));
}
