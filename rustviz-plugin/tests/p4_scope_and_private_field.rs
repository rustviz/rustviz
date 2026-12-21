mod model {
    pub struct Record {
        pub number: i32,
        secret: String,
    }

    impl Record {
        pub fn new() -> Self {
            Self { number: 0, secret: String::from("secret") }
        }
    }
}

fn main() {
    let mut q = model::Record::new();
    let whole = &mut q;
    let n = 1;
    whole.number = n;
    let part = &mut q.number;
    let m = 2;
    *part = m;
}

fn explicit_exit(n: i32) -> i32 {
    let x = n;
    return x;
}

fn consume(_: String) {}

fn conditional_value(choose: bool) {
    let resource = String::from("owned");
    if choose {
        consume(resource);
    }
}

fn normal_end(n: i32) {
    let x = n;
    let _read = x;
}
