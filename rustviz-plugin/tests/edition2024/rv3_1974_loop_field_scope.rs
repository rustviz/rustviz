struct Pair {
    a: String,
    b: String,
}

fn run(mut again: bool, consume: bool) {
    loop {
        let p = Pair { a: String::from("hi"), b: String::from("rust") };
        if again {
            again = false;
            continue;
        } else if consume {
            drop(p);
        }
        break;
    }
}

fn main() {
    run(true, false);
    run(false, true);
}
