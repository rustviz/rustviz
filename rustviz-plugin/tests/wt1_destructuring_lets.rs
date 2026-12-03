// A destructuring `let` (tuple, struct, slice and nested patterns): MIR
// stores the initializer's value into a temporary, then each binding's own
// store takes its part of it, after the initializer has run. None of the
// bindings exists inside its own initializer (E0425), so a store there only
// stages the pattern's value; each binding acquires its part where the
// `let` finishes.
struct P { x: String, y: String }

fn mk() -> (String, String) { (String::from("m"), String::from("k")) }

fn from_block(f: String) {
    let (a, _b) = {
        let t = (f, String::new());
        t
    };
    drop(a);
}

fn strukt(c: bool, p: P, q: P) {
    let P { x, y } = if c {
        p
    } else {
        q
    };
    drop(x);
    drop(y);
}

fn slice(c: bool, u: [String; 2], v: [String; 2]) {
    let [s, t] = match c {
        true => u,
        false => v,
    };
    drop(s);
    drop(t);
}

fn nested(c: bool, f: String, g: String, h: String) {
    let ((a, b), k) = if c {
        ((f, g), h)
    } else {
        return
    };
    drop(a);
    drop(b);
    drop(k);
}

fn lp(v: Vec<(String, String)>) {
    let mut it = v.into_iter();
    let (a, b) = loop {
        if let Some(p) = it.next() {
            break p;
        }
    };
    drop(a);
    drop(b);
}

fn call_arm(c: bool) {
    let (a, b) = if c {
        mk()
    } else {
        (String::new(), String::new())
    };
    drop(a);
    drop(b);
}
