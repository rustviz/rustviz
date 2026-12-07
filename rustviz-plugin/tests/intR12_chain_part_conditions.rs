// intR12 (D58.3): a move, store, borrow or drop in the right side of a
// `&&` / `||` runs only if the left side lets it run. Inside an `if` or
// `match` body (where bkfix2 5 drops the arm's label) and outside any arm,
// each such effect says its part's condition: "If `stop` is true: …".
fn take(s: String) -> bool { s.is_empty() }

pub fn and_in_if_body(outer: bool, stop: bool) {
    let mut s = String::from("old");
    if outer {
        let _ = stop && { s = String::new(); true };
        println!("arm");
    }
    println!("{s}");
}

pub fn or_in_if_body(outer: bool, go: bool) {
    let mut s = String::from("old");
    if outer {
        let _ = go || { s = String::new(); true };
        println!("arm");
    }
    println!("{s}");
}

pub fn nested_and_in_while(mut n: u32, stop: bool) {
    let mut s = String::from("old");
    while n > 0 && (stop && { s = String::new(); true }) {
        n -= 1;
    }
    println!("{s}");
}

pub fn if_and_push(a: bool) -> Vec<String> {
    let mut v = Vec::new();
    let s = String::from("x");
    if a && { v.push(s); true } {
        println!("pushed");
    }
    v
}

pub fn move_into_call_in_arm(outer: bool, stop: bool) {
    let s = String::from("old");
    if outer {
        let _ = stop && take(s);
        println!("arm");
    }
}

pub fn local_moved_in_arm(outer: bool, stop: bool) {
    let mut s = String::from("old");
    if outer {
        let _ = stop && { let t = String::from("t"); s = t; true };
        println!("arm");
    } else {
        println!("else");
    }
    println!("{s}");
}

pub fn and_outside_arms(stop: bool) {
    let mut s = String::from("old");
    let _ = stop && { s = String::new(); true };
    println!("{s}");
}

pub fn push_in_match_arm(k: u8, stop: bool) {
    let mut v = vec![1];
    match k {
        0 => {
            let _ = stop && { v.push(2); true };
            println!("zero");
        }
        _ => {}
    }
    println!("{v:?}");
}

pub fn stored_chain(c: bool) -> bool {
    let mut s = String::from("old");
    let ok = c && { s = "set".to_owned(); true };
    println!("{s}");
    ok
}

pub fn or_in_call_arg(stop: bool) {
    let mut t = String::from("a");
    std::hint::black_box(stop || { t = "b".to_owned(); false });
    println!("{t}");
}

fn main() {
    and_in_if_body(true, false);
    or_in_if_body(true, true);
    nested_and_in_while(2, true);
    println!("{:?}", if_and_push(false));
    move_into_call_in_arm(true, false);
    local_moved_in_arm(true, false);
    and_outside_arms(false);
    push_in_match_arm(0, false);
    println!("{}", stored_chain(false));
    or_in_call_arg(true);
}
