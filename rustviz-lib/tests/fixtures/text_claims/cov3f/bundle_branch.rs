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
    let t = String::from("xx");
    let a = &s;
    let b = if flag { a } else { &t };
    println!("{s} {b}");
    b.len()
}

fn bump_value(flag: bool) -> i32 {
    let mut x = 2;
    let r = &mut x;
    if flag {
        *r += 2;
    } else {
        *r += 3;
    }
    x
}

fn append(v: &mut String, flag: bool) {
    if flag {
        v.push('!');
    } else {
        v.push('!');
    }
}

fn main() {
    for flag in [false, true] {
        let mut v = String::from("ab");
        append(&mut v, flag);
        assert_eq!(v, "ab!");
        assert_eq!(v.len(), 3);
        assert_eq!(bump_value(flag), if flag { 4 } else { 5 });
        let count = Cell::new(0);
        assert_eq!(consume(flag, &count), flag as usize);
        assert_eq!(count.get(), 1);
        assert_eq!(choose(flag), if flag { 1 } else { 2 });
    }
}
