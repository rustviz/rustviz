// geo10 (loop_back_edge_move_992 `field`): a field moved out at the end of
// a loop body, after a fresh value was stored there. The loop can be left
// before any pass moves it (k = 0), so after the loop the field only *may*
// have been moved: its drop at the end is decided by a drop flag. The line
// below the loop must say "may be partially moved", never "p.name was moved
// out". The same for `while`, `for`, a labeled loop and a `break` in a match
// arm.
struct P { name: String, n: i32 }

fn plain(k: usize) {
    let mut p = P { name: String::from("a"), n: 1 };
    let mut i = 0;
    loop {
        if i >= k {
            break;
        }
        p.name = String::from("b");
        drop(p.name);
        i += 1;
    }
    println!("{}", p.n);
}

fn while_loop(k: usize) {
    let mut p = P { name: String::from("a"), n: 1 };
    let mut i = 0;
    while i < k {
        p.name = String::from("b");
        drop(p.name);
        i += 1;
    }
    println!("{}", p.n);
}

fn for_loop(k: usize) {
    let mut p = P { name: String::from("a"), n: 1 };
    for _ in 0..k {
        p.name = String::from("b");
        drop(p.name);
    }
    println!("{}", p.n);
}

fn labeled(k: usize) {
    let mut p = P { name: String::from("a"), n: 1 };
    let mut i = 0;
    'outer: loop {
        if i >= k {
            break 'outer;
        }
        p.name = String::from("b");
        drop(p.name);
        i += 1;
    }
    println!("{}", p.n);
}

fn match_break(k: usize) {
    let mut p = P { name: String::from("a"), n: 1 };
    let mut i = 0;
    loop {
        match i >= k {
            true => break,
            false => {}
        }
        p.name = String::from("b");
        drop(p.name);
        i += 1;
    }
    println!("{}", p.n);
}

fn main() {
    plain(0);
    while_loop(0);
    for_loop(0);
    labeled(0);
    match_break(0);
}
