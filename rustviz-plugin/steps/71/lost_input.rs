fn keep(n: i32) -> i32 { n }

fn pair(c: bool) {
    let a = keep(if c { 1 } else { 2 });
    let b = (a, keep(if c { 1 } else { 2 }));
}

struct Page {
    number: i32,
}

fn record(c: bool) {
    let p = Page {
        number: keep(match c { true => 1, _ => 2 }),
    };
}

struct Total(i32);

fn constructor(c: bool) {
    let total = Total(keep(if c { 1 } else { 2 }));
}

fn through(c: bool, slot: &mut i32) {
    *slot = keep(match c { true => 1, _ => 2 });
}

fn separate(c: bool, slot: &mut i32) {
    let n = keep(match c { true => 1, _ => 2 });
    *slot = n;
}
