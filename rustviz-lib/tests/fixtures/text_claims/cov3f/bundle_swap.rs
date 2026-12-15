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

fn choose(flag: bool) -> usize {
    let mut s = if flag {
        String::from("x")
    } else {
        String::from("y")
    };
    let mut t = String::from("ab");
    let a = &mut s;
    std::mem::swap(a, &mut t);
    println!("{s}");
    s.len() + t.len()
}

fn bump_value(_flag: bool) -> i32 {
    let mut x = 2;
    let r = &mut x;
    let mut second = 4;
    std::mem::swap(r, &mut second);
    assert_eq!(second, 2);
    x
}

fn append(v: &mut String, _flag: bool) {
    let mut s = String::from("xx");
    std::mem::swap(v, &mut s);
    v.push('!');
}

fn main() {
    for flag in [false, true] {
        let mut v = String::from("ab");
        append(&mut v, flag);
        assert_eq!(v, "xx!");
        assert_eq!(v.len(), 3);
        assert_eq!(bump_value(flag), 4);
        let count = Cell::new(0);
        assert_eq!(consume(flag, &count), flag as usize);
        assert_eq!(count.get(), 1);
        assert_eq!(choose(flag), 3);
    }
}
