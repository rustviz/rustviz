// vfix7: code after a diverging expression is unreachable, and rustc
// doesn't borrow-check it (each function moves `s` there and still uses
// `s` afterwards, which compiles). Nothing here may say the borrow checker
// checks that code.
#![allow(unreachable_code)]
fn take(_s: String) {}
fn stop() -> ! {
    panic!("stop")
}

fn after_return(c: bool) {
    let s = String::from("a");
    if c {
        return;
        take(s);
    }
    println!("{s}");
}

fn after_break(v: Vec<u8>) {
    let s = String::from("a");
    for _x in v {
        break;
        take(s);
    }
    println!("{s}");
}

fn after_continue(v: Vec<u8>) {
    let s = String::from("a");
    for _x in v {
        continue;
        take(s);
    }
    println!("{s}");
}

fn after_panic(c: bool) {
    let s = String::from("a");
    if c {
        panic!("stop");
        take(s);
    }
    println!("{s}");
}

fn after_exit(c: bool) {
    let s = String::from("a");
    if c {
        std::process::exit(1);
        take(s);
    }
    println!("{s}");
}

fn after_endless_loop(c: bool) {
    let s = String::from("a");
    if c {
        loop {}
        take(s);
    }
    println!("{s}");
}

fn after_never_call(c: bool) {
    let s = String::from("a");
    if c {
        stop();
        take(s);
    }
    println!("{s}");
}

fn main() {
    after_return(false);
    after_break(vec![]);
    after_continue(vec![]);
    after_panic(false);
    after_exit(false);
    after_endless_loop(false);
    after_never_call(false);
}
