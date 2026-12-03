// S2: a `let` binding exists only from its completed binding occurrence on
// (rustc's ForLet read, after the initializer has run). MIR stores a block's,
// a loop's or an arm's value straight into the binding's slot, but the
// binding isn't in scope inside its own initializer (E0425): those stores
// stage the initializer's value; the binding acquires it where the `let`
// finishes.
fn make(t: String) -> String {
    t
}

fn labeled(c: bool) {
    let s = 'b: {
        if c { break 'b String::from("a"); }
        String::from("b")
    };
    println!("{}", s);
}

fn block_init() {
    let s = {
        let t = String::from("t");
        t
    };
    println!("{}", s);
}

fn multiline_call() {
    let t = String::from("t");
    let s = make(
        t,
    );
    println!("{}", s);
}

fn divergent(o: Option<String>) {
    let s = match o {
        Some(v) => v,
        None => return,
    };
    println!("{}", s);
}

fn loop_init(c: bool) {
    let s = loop {
        if c { break String::from("a"); }
    };
    println!("{}", s);
}

fn same_row(c: bool) {
    {
        let s = 'b: {
            if c { break 'b String::from("a"); }
            String::from("b")
        }; drop(s); }
}
