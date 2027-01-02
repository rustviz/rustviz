#![allow(unused)]

fn sign_a_letter(msg: String, ready: bool, a: String, b: String) {
    let out = msg + if ready { &a } else { &b };
    println!("{out}");
}

fn build_greeting(mut msg: String, excited: bool, a: String, b: String) {
    msg += if excited {
        &a
    } else {
        &b
    };
    println!("{msg}");
}

fn sign_again(msg: String, ready: bool, a: String, b: String) {
    let out = msg + if ready {
        &a
    } else {
        &b
    };
    println!("{out}");
}

fn start_a_letter(first: bool, a: String, b: String) -> String {
    (if first { a } else { b }) + "!"
}

fn a_full_stop(mut msg: String, ready: bool) {
    msg += if ready { "!" } else { "." };
}

fn choose_a_title(msg: String, n: i32, a: String, b: String) -> String {
    msg + match n { 1 => &a, _ => &b }
}

fn several_lines(mut msg: String, n: i32, a: String, b: String) {
    msg += match n {
        1 => &a,
        _ => &b,
    };
    println!("{msg}");
}

fn two_choices(ready: bool, first: bool, a: String, b: String) {
    let line = (if ready { a } else { b }) + if first { "!" } else { "." };
    println!("{line}");
}

fn add_to_list(msg: String, n: i32, a: String, b: String) {
    let names = vec![msg + match n { 1 => &a, _ => &b }];
    println!("{names:?}");
}

fn on_a_list(ready: bool, a: String, b: String, d: String) {
    let v = vec![a + if ready { &b } else { &d }];
    println!("{}", v.len());
}
