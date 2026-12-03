// M0 (rv3): value and occurrence identity. Each function pins one case
// the value-flow service decides from MIR, checked against rustc:
// `if let [x, rest @ ..] = v.as_slice()` borrows an element and a subslice
// of the slice as_slice returns, not the whole result; a parameter's
// incoming reference saved in a local survives the parameter's
// reassignment; a branch's two values are complete alternatives, including
// the supported slice iterator's element view; an `Err` arm can't take the
// payload of an `Ok` value; a branch's value passed to a call comes from
// a or b on their own paths; a call result put in a struct literal is
// passed inside that struct.
struct P { name: String }

fn take(_s: String) {}

fn make() -> String { String::from("m") }

fn slices() {
    let v = vec![1, 2, 3];
    if let [x, rest @ ..] = v.as_slice() {
        println!("{} {:?}", x, rest);
    }
}

fn saved<'a>(mut r: &'a String, next: &'a String) -> usize {
    let kept = r;
    r = next;
    kept.len() + r.len()
}

fn alternatives(flag: bool) {
    let a = String::from("a");
    let b = String::from("b");
    let v = vec![String::from("c")];
    let r = if flag { &a } else { &b };
    println!("{}", r);
    let r2 = if flag { &a } else { v.iter().next().unwrap() };
    println!("{}", r2);
}

fn variants() {
    match Ok::<String, String>(make()) {
        Ok(r) => println!("{}", r),
        Err(e) => println!("{}", e),
    }
}

fn branch_value(c: bool) {
    let a = String::from("a");
    let b = String::from("b");
    take(if c { a } else { b });
}

fn wrapped() {
    let b = Box::new(P { name: String::from("p") });
    println!("{}", b.name);
}

fn main() {
    slices();
    let s = String::from("s");
    let t = String::from("t");
    println!("{}", saved(&s, &t));
    alternatives(true);
    variants();
    branch_value(true);
    wrapped();
}
