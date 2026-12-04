// D33: a loop-body local declared after a guard that ends the pass early
// (`continue`, `break`, `return`) is created only by the passes that get
// past the guard; one declared before the guard is created by every pass.
fn main() {
    for x in 0..4 {
        let before = String::from("b");
        if x == 1 { continue; }
        let after = String::from("a");
        println!("{} {} {}", before, after, x);
    }
    let mut n = 0;
    loop {
        n += 1;
        if n > 3 { break; }
        let late = String::from("l");
        println!("{}", late);
    }
    early(3);
    inner(vec![1, 2]);
}

fn early(m: i32) {
    let mut i = 0;
    while i < m {
        i += 1;
        if i == 2 { return; }
        let past = String::from("p");
        println!("{}", past);
    }
}

// A `break` out of an inner loop doesn't end the outer pass.
fn inner(v: Vec<i32>) {
    for x in v {
        for y in 0..x {
            if y > 0 { break; }
        }
        let every = String::from("e");
        println!("{} {}", every, x);
    }
}

// A `?` in the body before the declaration ends the passes that fail it.
fn tried(v: Vec<Option<i32>>) -> Option<i32> {
    for o in v {
        o?;
        let got = String::from("g");
        println!("{}", got);
    }
    Some(0)
}
