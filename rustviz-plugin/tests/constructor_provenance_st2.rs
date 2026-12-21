// st2: a binding given a newly built aggregate says what was built (its
// constructor as written) and what each operand is: moved in, copied, a
// call's result, a constant or a reference.
#[derive(Debug)]
struct Point { x: i32, y: i32 }
struct Holder<'a> { r: &'a String, n: i32 }
use std::option::Option::Some as One;

fn make() -> String { String::from("m") }

fn built() {
    let x = 1;
    let y = 2;
    let p = Point { x, y };
    let s = String::from("a");
    let o = One(s);
    let n = 5;
    let t2 = String::from("b");
    let t = (n, t2);
    let k = String::from("k");
    let h = Holder { r: &k, n };
    let q = (make(), 3, String::from("w"));
    let v = String::from("v");
    let nest = (Some(v), [x, y], None::<i32>);
    let big = (x, y, n, p.x, 7);
    if let One(inside) = One(n) { let _ = inside; }
    println!("{:?} {} {} {}", p, h.n, h.r, big.0);
    let _ = (o, t, q, nest);
}

fn unit_payload() {
    let r: Result<i32, ()> = Err(());
    let _ = r;
}

// D21: a nested aggregate names one inner level; deeper ones are counted.
// `vec!` creates its value (a macro has no callee the student wrote).
struct P { a: i32 }
struct Q { b: P }
struct R { q: Q }

fn nested() {
    let qq = Q { b: P { a: 6 } };
    let rr = R { q: Q { b: P { a: 6 } } };
    let vv = vec![String::from("e")];
    let _ = (qq.b.a, rr.q.b.a, vv);
}
