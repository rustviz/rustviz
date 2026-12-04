// bk1: sibling contexts of the Book pass's wrong items (book-pass-intK.md
// W1-W6), each checked against rustc in the report's probes.
struct Rect { w: u32, h: u32 }
impl Rect {
    // W2: two reference parameters, two loans; `||` this time.
    fn wider_or_taller(&self, other: &Rect) -> bool {
        self.w > other.w || self.h > other.h
    }
    // W3: a getter returning a copy (no borrow reaches the caller) ...
    fn width(&self) -> u32 {
        self.w
    }
    // ... and one returning a reference (the borrow does).
    fn width_ref(&self) -> &u32 {
        &self.w
    }
}

struct Pair { a: String, b: String }

fn main() {
    // W1: the scope of `r` ends at the closing brace, not inside the macro.
    let s = String::from("hi");
    let r = &s;
    assert_eq!(r.len(), 2);
    assert!(r.len() == 2);
    println!("{}", s);

    let r1 = Rect { w: 3, h: 4 };
    let r2 = Rect { w: 1, h: 2 };
    println!("{}", r1.wider_or_taller(&r2));
    let mut c = Rect { w: 5, h: 6 };
    let w = c.width();
    c.w = 7; // compiles: `w` holds no borrow of `c`
    println!("{} {} {}", w, c.w, c.width_ref());

    // W4: `s2` exists only in the `Some` arm.
    let opt = Some(String::from("x"));
    if let Some(s2) = &opt {
        println!("{}", s2);
    }
    match &opt {
        Some(s3) => println!("{}", s3),
        None => {}
    }
    println!("{:?}", opt);

    // W5: `best` is returned, so its loan lives to the end of `pick`.
    let v = vec![1, 5, 3];
    let five = 5;
    println!("{}", pick(&v, &five));

    // W6: every field moved out: nothing usable, nothing to drop.
    let p = Pair { a: String::from("a"), b: String::from("b") };
    let Pair { a, b } = p;
    println!("{} {}", a, b);
}

fn pick<'a>(list: &'a [i32], other: &'a i32) -> &'a i32 {
    let mut best = &list[0];
    if *other > *best {
        best = other;
    }
    best
}
