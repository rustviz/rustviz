#![allow(unused)]

struct Parcel {
    left: Option<String>,
    right: Option<String>,
}

struct Card {
    name: String,
    id: i32,
}

fn check(p: &Option<String>) {}
fn pay(n: i32) {}

fn inside(mut p: Parcel) {
    let whole = &mut p;
    let part = &mut whole.left;
    if let Some(t) = part {
        *t = String::new();
    }
    check(&whole.right);
}

fn record(mut p: Option<Card>) {
    let q = &mut p;
    if let Some(Card { name, id }) = q {
        *id = 9;
        name.clear();
        pay(*id);
    }
}

fn pick(left: &mut Option<i32>, right: &mut Option<i32>, c: bool) {
    let p = if c { left } else { right };
    if let Some(t) = p {
        *t = 4;
    }
}

fn fields(left: &mut Card, right: &mut Card, c: bool) {
    let p = if c { left } else { right };
    let t = &mut p.name;
    t.clear();
}

fn twice(p: &mut Option<i32>) {
    if let Some(x) = p {
        *x = 7;
    }
    if let Some(x) = p {
        pay(*x);
    }
}
