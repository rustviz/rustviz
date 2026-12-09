// bkfix3: the Book review's findings, each in its sibling contexts.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;
use std::thread;

// Item 1: runs of spaces inside string literals (a binding's referent, a
// condition) keep their width.
fn literal_spaces(s: &str) -> usize {
    let pad = "   ";
    if s == "a  b" {
        return pad.len();
    }
    s.len()
}

// Items 2-3: a call that only reads a value with interior mutability isn't
// said to change it; one that can still is.
fn interior_reads() {
    let c = Cell::new(1);
    let n = c.get();
    c.set(n + 1);
    let cells = vec![Cell::new(1)];
    let k = cells.len();
    let r = RefCell::new(vec![1]);
    let len = r.borrow().len();
    r.borrow_mut().push(len + k);
    let shared = Rc::new(RefCell::new(5));
    let other = Rc::clone(&shared);
    let five = *shared.borrow();
    *other.borrow_mut() += five;
    let m = Mutex::new(0);
    *m.lock().unwrap() += 1;
}

fn read_through(r: &RefCell<i32>) -> i32 {
    *r.borrow()
}

// Item 5 (c9_08): a closure's parameter gets the payload of the receiver.
fn payloads(res: Result<i32, String>, opt: Option<String>) -> usize {
    let a = res.unwrap_or_else(|e| e.len() as i32);
    let b = opt.map(|s| s.len()).unwrap_or(0);
    a as usize + b
}

// Item 5 (c13_04): a value moved into a closure passed to a call is
// dropped with the closure; on a spawned thread, there.
fn captured_drops() {
    let list = vec![1, 2, 3];
    thread::spawn(move || println!("{list:?}")).join().unwrap();
    let names = vec![String::from("a")];
    let count = Some(1).map(move |x| x + names.len());
    let kept = vec![4];
    let back = thread::spawn(move || kept).join().unwrap();
    println!("{count:?} {back:?}");
}

// Item 6 (m_15): a field column ends with its binding.
struct Stack {
    items: Vec<i32>,
    label: String,
}

fn fields() {
    let s = Stack { items: Vec::new(), label: String::from("s") };
    println!("{}", s.items.len());
    let t = Stack { items: vec![1], label: String::from("t") };
    let label = t.label;
    println!("{} {}", t.items.len(), label);
}

fn main() {
    literal_spaces("a  b");
    interior_reads();
    read_through(&RefCell::new(1));
    payloads(Err(String::from("bad")), None);
    captured_drops();
    fields();
}

// Judge follow-up (rv3_issues/1702): a capture the body takes out through
// `&mut` (`mem::take`, `Option::take`) isn't dropped with the closure: the
// closure is left holding an empty value.
fn run_once<T>(mut f: impl FnMut() -> T) -> T { f() }

fn taken_captures() {
    let mut text = String::from("t");
    let out = run_once(move || std::mem::take(&mut text));
    let mut slot = Some(String::from("o"));
    let got = run_once(move || slot.take());
    println!("{out} {got:?}");
}
