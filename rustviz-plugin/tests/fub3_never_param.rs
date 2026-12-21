// fubatch3 item 1: the parameters of a function or closure that never
// returns. Each path through the body ends at a panic, a loop that never
// ends or `process::exit`: MIR has no scope end for the parameter, only the
// panic's cleanup edge, which drops what needs dropping (`give_up`'s `s`).
// Base said "k goes out of scope" where the panic leaves.
fn spin(k: u32) -> ! {
    if k > 3 { panic!("big") } else { loop {} }
}

fn check(r: &String) -> ! {
    if r.len() > 3 {
        panic!("big")
    } else {
        std::process::exit(1)
    }
}

fn give_up(s: String) -> ! {
    if s.len() > 3 { panic!("big") } else { loop {} }
}

fn main() {
    let m = |k: u32| if k > 3 { panic!("big") } else { loop {} };
    if 1 > 5 {
        m(1);
    }
    if 2 > 5 {
        spin(1);
    }
    if 3 > 5 {
        check(&String::new());
    }
    give_up(String::new());
}
