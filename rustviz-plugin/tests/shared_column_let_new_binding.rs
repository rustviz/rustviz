// lfS: a `let` in a branch or loop body that reuses the name of an
// earlier variable whose scope has ended starts a new variable sharing
// that column (#931). Its first value is a binding, not "assigned a new
// value": the earlier variable's storage ended before it (MIR has a
// separate local and a StorageDead between them). A real reassignment
// (`m = 2`) still says so.
struct P {
    name: String,
    n: i32,
}

fn copy_whole(c: bool) {
    {
        let k = 1;
        println!("{}", k);
    }
    if c {
        {
            let k = 2;
            println!("{}", k);
        }
    }
}

fn reference(c: bool) {
    let a = String::from("a");
    {
        let r = &a;
        println!("{}", r);
    }
    if c {
        {
            let r = &a;
            println!("{}", r);
        }
    }
}

fn tuple_parts(c: bool) {
    {
        let t = (String::from("a"), 1);
        println!("{} {}", t.0, t.1);
    }
    while c {
        let t = (String::from("b"), 2);
        println!("{} {}", t.0, t.1);
        break;
    }
}

fn match_arm(n: i32) {
    {
        let p = P { name: String::from("a"), n: 1 };
        println!("{} {}", p.name, p.n);
    }
    match n {
        0 => {
            let p = P { name: String::from("b"), n: 2 };
            println!("{} {}", p.name, p.n);
        }
        _ => {}
    }
}

fn real_reassign(c: bool) {
    let mut m = 1;
    println!("{}", m);
    if c {
        m = 2;
        println!("{}", m);
    }
}

fn main() {
    copy_whole(true);
    reference(true);
    tuple_parts(true);
    match_arm(0);
    real_reassign(true);
}
