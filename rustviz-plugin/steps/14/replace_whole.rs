#![allow(unused)]

struct Pair(String, String);

fn tuple(mut p: (String, String), a: String, b: String) {
    let r = &p;
    p = (a, b);
}

fn record(mut p: Pair, a: String, b: String) {
    let r = &p;
    p = Pair(a, b);
}

fn last(mut p: (String,), a: String) {
    p = ({
        let before = p;
        a
    },);
}

fn replace_twice(mut p: Pair, a: String, b: String, c: String, d: String) {
    p = Pair(a, {
        p = Pair(b, c);
        d
    });
}

fn patch(mut p: Pair, a: String) -> Pair {
    Pair { 0: a, ..p }
}

fn after(a: String) {
    let p = Some(a);
}
