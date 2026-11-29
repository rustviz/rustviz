struct Holder<'a> {
    r: &'a String,
    n: i32,
}

struct Pair {
    a: String,
    b: String,
}

impl Pair {
    fn get_a(&self) -> &String {
        &self.a
    }
}

static STATIC: String = String::new();

fn holder<'a>(_: &'a String) -> Holder<'a> {
    Holder { r: &STATIC, n: 0 }
}

fn observe(s: &String, (): ()) {
    println!("{s}");
}

fn demo(keep: bool) {
    let mut s2 = String::from("hi");
    let mut h = holder(&s2);
    let _ = s2.len();
    let p = Pair { a: String::from("new"), b: String::from("other") };
    if keep {
        let _ = s2.len();
        println!("{s2}");
    } else {
        observe(&s2, { h.r = p.get_a(); });
        s2.clear();
    }
}

fn main() {
    demo(true);
    demo(false);
}
