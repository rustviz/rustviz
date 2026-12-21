// #2025/#2026: walks over a recursive enum by reference. `cur = next`
// (next: &Box<List> or &mut Box<List>) is a deref coercion: cur gets a
// reference to the List inside next's Box. The loans are of the data cur
// points to (`&(*cur as Cons).1`), never of cur, so no tooltip says "A
// borrow of cur ends here".
enum List { Cons(i32, Box<List>), Nil }

fn bump(list: &mut List) {
    let mut cur = list;
    while let List::Cons(v, next) = cur {
        *v += 1;
        cur = next;
    }
}

fn sum(list: &List) -> i32 {
    let mut s = 0;
    let mut cur = list;
    loop {
        match cur {
            List::Cons(v, next) => { s += *v; cur = next; }
            List::Nil => break,
        }
    }
    s
}

fn main() {
    let mut l = List::Cons(1, Box::new(List::Cons(2, Box::new(List::Nil))));
    bump(&mut l);
    println!("{}", sum(&l));
}
