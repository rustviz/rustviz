fn replaced(flag: bool) {
    let mut s = String::from("old");
    if flag {
        drop(s);
        s = String::from("new");
    }
    println!("{}", s);
}

fn initialized(flag: bool) {
    let s;
    if flag {
        return;
    } else {
        s = String::from("on the continuing path");
    }
    println!("{}", s);
}

fn main() {
    replaced(true);
    replaced(false);
    initialized(true);
    initialized(false);
}
