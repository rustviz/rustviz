fn present(ticket: &String) -> bool { true }

fn one(ticket: String) {
    if !present(&ticket) {
        println!("{ticket}");
    }
}

fn another(n: i32, message: String) {
    if (
        ! /* the test ends on the next line */ (n != 0)
    ) {
        println!("{message}");
    }
}

fn either(a: bool, b: bool, s: String) {
    if !(!(a)) {
        let saved = s;
    } else if !b {
        println!("{s}");
    }
}

fn always(s: String) {
    if !false {
        let saved = s;
    }
}

fn empty(c: bool) {
    if !c {}
}
