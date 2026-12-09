// shape: control flow: a match arm placed after its continuation in source row order.
// Found by str8 (CR50).
fn touch(s: &mut String) {
    s.push('!');
}

fn loop_match_arm_before_top() {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let mut r = &mut a;
    let mut step = 0;
    loop {
        r.push('.');
        match step {
            0 => {
                r = &mut b;
                step = 1;
            }
            _ => break,
        }
    }
    println!("{} {}", a, b);
}

fn call_continuation_above_arms(flag: bool) {
    let mut a = String::from("a");
    let mut b = String::from("b");
    let r = &mut a;
    match flag {
        true => r.push('+'),
        false => println!("{}", r),
    }
    touch(match flag {
        true => &mut a,
        false => &mut b,
    });
    println!("{} {}", a, b);
}

fn main() {
    loop_match_arm_before_top();
    call_continuation_above_arms(true);
    call_continuation_above_arms(false);
}
