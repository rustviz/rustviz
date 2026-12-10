// txfix4: what a panic's unwinding drops, where a value's own part was
// never moved on that path. An enum whose other variant's payload is moved
// on another path (`Ok(n) => consume(n)`) is whole on the Err path, so it
// is dropped whole there (MIR: the cleanup switches on the discriminant and
// runs `drop(_1)` for Err), in a match arm, an `if let`'s else branch and a
// struct's enum field. A Box whose contents were moved out (`consume(*b)`)
// only has its allocation freed (MIR: `<Box<String> as Drop>::drop`, with
// no drop of `*b`); one with a part left (`b.0` moved, `b.1` not) drops
// that part too.
#![allow(dead_code)]

fn consume<T>(v: T) { drop(v); }

fn match_arm(r: Result<String, String>) {
    match r {
        Ok(n) => consume(n),
        Err(_) => panic!("bad"),
    }
}

fn else_branch(r: Result<String, String>, c: bool) {
    if let Ok(n) = r {
        consume(n);
    } else if c {
        panic!("c");
    }
}

struct W { r: Result<String, String>, t: String }

fn field(w: W) {
    let W { r: Ok(n), .. } = w else { panic!("w"); };
    consume(n);
}

fn boxed(b: Box<String>) {
    consume(*b);
    panic!("stop");
}

fn boxed_part(b: Box<(String, String)>) {
    consume(b.0);
    panic!("p");
}

fn main() {
    match_arm(Ok(String::new()));
    else_branch(Ok(String::new()), false);
    field(W { r: Ok(String::new()), t: String::new() });
}

// txfix4 follow-up: with every part that needs drop moved out (w.r's active
// Ok payload, then w.t), nothing of w is dropped at its scope end (MIR: the
// end's drop of w.r switches on the discriminant and drops nothing for Ok).
// On the `else` path nothing was moved, so w is dropped whole there.
fn field_all(w: W) {
    let W { r: Ok(n), t } = w else { return; };
    consume(n);
    consume(t);
}
