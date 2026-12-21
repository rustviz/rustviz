// vfix7: code that never runs because a condition is always `false` is
// still borrow-checked (rustc rejects a use after a move there, E0382),
// but code after a diverging expression (`return`, `break`, `continue`,
// `panic!`, `process::exit`, `loop {}`, a `-> !` call) is unreachable:
// rustc drops it from MIR before borrow checking. Each function below has
// such unreachable code inside an `if false` block, and still uses `s`
// after the block. It compiles, which shows the borrow checker never saw
// the move into `take`. The note on the dead block must not say the
// borrow checker checks all of it.
#![allow(unreachable_code)]
fn take(_s: String) {}
fn stop() -> ! {
    panic!("stop")
}

fn after_return(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            return;
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_break() {
    let s = String::from("a");
    if false {
        loop {
            let r = &s;
            break;
            take(s);
        }
        println!("{s}");
    }
    println!("{s}");
}

fn after_labeled_break() {
    let s = String::from("a");
    if false {
        'a: {
            let r = &s;
            break 'a;
            take(s);
        }
        println!("{s}");
    }
    println!("{s}");
}

fn after_continue(v: Vec<bool>) {
    let s = String::from("a");
    if false {
        for x in v {
            if x {
                continue;
                take(s);
            }
            println!("{x}");
        }
        println!("{s}");
    }
    println!("{s}");
}

fn after_panic(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            panic!("stop");
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_exit(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            std::process::exit(1);
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_endless_loop(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            loop {}
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn after_never_call(c: bool) {
    let s = String::from("a");
    if false {
        let r = &s;
        if c {
            stop();
            take(s);
        }
        println!("{r}");
    }
    println!("{s}");
}

fn main() {
    after_return(false);
    after_break();
    after_labeled_break();
    after_continue(vec![true]);
    after_panic(false);
    after_exit(false);
    after_endless_loop(false);
    after_never_call(false);
}
