struct Holder<'a> {
    r: &'a String,
    n: i32,
}

struct Pair {
    a: String,
    b: String,
}

impl Pair {
    fn get_a(&self) -> &String {
        &self.a
    }
}

fn make() -> String {
    String::from("made")
}

fn take(_s: String) {}

fn id<T>(t: T) -> T {
    t
}

fn mut_gen<T>(_t: &mut T) {}

fn holder<'a>(s: &'a String) -> Holder<'a> {
    Holder { r: s, n: 0 }
}

fn main() {
    let s = String::from("hey");
    let s2 = String::from("hi");
    let mut h = holder(&s2);
    let s3 = if s2.len() > 1 {
        if s2.len() > 1 {
            println!("{} {}", h.n, s2);
            println!("{}", h.r);
        } else {
            let mut b = Box::new(String::from("abc"));
        }
        id(s)
    } else {
        make()
    };
    mut_gen(&mut h);
    println!("{}", h.r);
    take(s2.clone());
    if s2.len() > 1 {
        println!("{} {}", h.r, s2);
        let s4 = String::from("x");
    }
    let p = Pair { a: String::from("hey"), b: String::from("hey") };
    if s3.len() > 1 {
        if s2.len() > 1 {
            let mut s5 = s2.to_string();
        } else if s2.len() > 1 {
            println!("{}", s3);
            let mut s6 = s2;
        } else {
            println!("{}", s3);
            let r = &p.b;
            println!("{}", s2);
        }
    } else if s2.len() > 1 {
        let _ = s3;
        h.r = p.get_a();
        println!("{}", h.n);
    } else {
        println!("{}", s3);
    }
}
