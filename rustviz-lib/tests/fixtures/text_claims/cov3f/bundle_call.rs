use std::cell::Cell;

struct Ticket<'a>(&'a Cell<usize>);
impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

fn consume(flag: bool, count: &Cell<usize>) -> usize {
    let ticket = Ticket(count);
    if flag {
        drop(ticket);
    }
    count.get()
}

fn read(s: &str) -> usize {
    s.len()
}
fn choose(flag: bool) -> usize {
    let s = if flag {
        String::from("x")
    } else {
        String::from("y")
    };
    let a = &s;
    let len = read(a);
    let text = format!("{s}");
    text.len() + len
}

fn add(x: &mut i32) {
    *x += 2;
}
fn bump_value(_flag: bool) -> i32 {
    let mut x = 2;
    let r = &mut x;
    add(r);
    x
}

fn append(v: &mut String, _flag: bool) {
    v.push_str("cd");
}

fn main() {
    for flag in [false, true] {
        let mut v = String::from("ab");
        append(&mut v, flag);
        assert_eq!(v, "abcd");
        assert_eq!(v.len(), 4);
        assert_eq!(bump_value(flag), 4);
        let count = Cell::new(0);
        assert_eq!(consume(flag, &count), flag as usize);
        assert_eq!(count.get(), 1);
        assert_eq!(choose(flag), 2);
    }
}
