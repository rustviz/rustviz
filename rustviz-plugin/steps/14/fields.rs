#![allow(unused)]

struct Pair(String, String);

struct Parcel {
    first: String,
    second: String,
}

fn together(a: String, b: String) {
    let p = Pair(a, b);
}

fn named(first: String, second: String) -> Parcel {
    let p = Parcel { second, first };
    p
}

fn refill(mut a: String, b: String) -> Parcel {
    let p = Parcel {
        second: a,
        first: {
            a = b;
            a
        },
    };
    p
}

fn positions(mut n: i32) {
    let pair = (n, {
        n = 8;
        n
    });
    let again = pair;
}

fn one(x: String) {
    let p = (x,);
    let q = p;
}
