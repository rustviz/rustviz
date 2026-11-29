struct Trace(&'static str);

impl Drop for Trace {
    fn drop(&mut self) { println!("{}", self.0); }
}

fn mixed((ref x, y): (Trace, Trace)) {
    println!("{}", y.0);
    println!("{}", x.0);
}

fn wildcard(_: Trace, early: bool) {
    if early { return; }
    println!("fallthrough");
}

mod model {
    pub struct Record {
        pub number: i32,
        secret: String,
    }

    impl Record {
        pub fn new() -> Self { Self { number: 0, secret: String::from("secret") } }
        pub fn reset(&mut self) { self.secret.clear(); }
    }
}

fn private_call() {
    let mut q = model::Record::new();
    q.reset();
}

fn private_join(flag: bool) {
    let mut q = model::Record::new();
    let r = if flag { let whole = &mut q; &mut whole.number } else { &mut q.number };
    println!("before use");
    *r += 1;
}

struct Inner { field: String }
impl Inner {
    fn touch(&self) { println!("{}", self.field); }
}
struct Pair { left: Inner, right: String }
impl Pair {
    fn new() -> Self { Self { left: Inner { field: String::new() }, right: String::new() } }
    fn show(&self) { println!("{}", self.right); }
}
fn shadow(flag: bool) {
    if flag {
        let p = Pair::new();
        p.show();
    } else {
        let p = Pair::new();
        p.show();
    }
}
fn arm_only(flag: bool) {
    let p = Pair::new();
    if flag { p.show(); } else { println!("bypass"); }
}
fn nested() {
    let p = Pair::new();
    p.show(); p.left.touch();
}

fn projected_terminal(stop: fn() -> !) {
    let field = &Pair::new().right;
    println!("{field}");
    stop();
}

fn projected_exit(flag: bool) {
    let field = &Pair::new().right;
    if flag { panic!("terminal"); }
    println!("{field}");
    return;
}

fn break_carried() -> Trace {
    let mut n = 0;
    loop {
        n += 1;
        let item = Trace("iteration");
        if n == 2 { break item; }
        if true { drop(item); }
    }
}

fn main() {
    mixed((Trace("left"), Trace("right")));
    wildcard(Trace("early"), true);
    wildcard(Trace("normal"), false);
    private_call();
    private_join(true);
    private_join(false);
    shadow(true);
    shadow(false);
    arm_only(false);
    nested();
    projected_exit(false);
    drop(break_carried());
}

fn conditional_terminal(stop: fn() -> !, flag: bool, fallback: &String) {
    let field = if flag { &Pair::new().right } else { fallback };
    println!("{field}");
    stop();
}
