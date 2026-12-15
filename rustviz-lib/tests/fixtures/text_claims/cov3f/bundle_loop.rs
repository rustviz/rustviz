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
    let s = if flag {
        String::from("x")
    } else {
        String::from("y")
    };
    let mut n = 0;
    for _ in 0..2 {
        let a = &s;
        println!("{s}");
        n += a.len();
    }
    n
}

fn bump_value(_flag: bool) -> i32 {
    let mut x = 2;
    let r = &mut x;
    for _ in 0..2 {
        *r += 1;
    }
    x
}

fn append(v: &mut String, _flag: bool) {
    for _ in 0..2 {
        v.push('!');
    }
}

fn main() {
    for flag in [false, true] {
        let mut v = String::from("ab");
        append(&mut v, flag);
        assert_eq!(v, "ab!!");
        assert_eq!(v.len(), 4);
        assert_eq!(bump_value(flag), 4);
        let count = Cell::new(0);
        assert_eq!(consume(flag, &count), flag as usize);
        assert_eq!(count.get(), 1);
        assert_eq!(choose(flag), 2);
    }
}
