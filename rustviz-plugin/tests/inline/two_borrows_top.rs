pub struct Pair { a: String, b: String }

pub fn alone(s: String, c: bool) {
    let r = &s;
    if c {
        drop(s);
    } else {
        println!("{r}");
    }
}

pub fn other_branch(s: String, n: usize) -> usize {
    let r = &s;
    let r2 = &s;
    let mut k = 0;
    if n > 3 {
        k = r2.len();
    } else {
        k += 1;
    }
    k + r.len()
}

pub fn holder_written_again(s: String, t: String, c: bool) -> usize {
    let r = &s;
    let mut r2 = &s;
    if c {
        r2 = &t;
    }
    r2.len() + r.len()
}

pub fn perhaps_another(s: String, t: String, c: bool, d: bool) {
    let r = if c { &s } else { &t };
    let r2 = &s;
    if d {
        println!("no");
    } else {
        println!("{r2}");
    }
    println!("{r}");
}

pub fn part_and_whole(p: Pair, c: bool) {
    let r = &p.a;
    let r2 = &p;
    if c {
        println!("no");
    } else {
        println!("{}", r2.b);
    }
    println!("{r}");
}

pub fn other_field(p: Pair, c: bool) {
    let r = &p.a;
    let r2 = &p.b;
    if c {
        println!("no");
    } else {
        println!("{r2}");
    }
    println!("{r}");
}

pub fn passed_on(s: String, c: bool) {
    let r = &s;
    let last = r;
    let r2 = &s;
    if c {
        println!("no");
    } else {
        println!("{r2}");
    }
    println!("{last}");
}
