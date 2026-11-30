struct Holder<'a> {
    r: &'a String,
    n: i32,
}

fn take(_s: String) {}

fn id<T>(t: T) -> T {
    t
}

fn mut_gen<T>(_t: &mut T) {}

fn main() {
    let s = String::from("rust");
    let mut h = Holder { r: &s, n: 1 };
    let r = &s;
    mut_gen(&mut h);
    let c = || s.len();
    c();
    println!("{}", h.r);
    if s.len() > 1 {
        let r2 = r;
    } else if s.len() > 1 {
        if s.len() > 1 {
            drop(s);
            let mut s2 = String::from("abc");
        }
    } else {
        if r.is_empty() {
            let x = &s[..];
            let Holder { r: r3, .. } = h;
            if s.len() > 1 {
                return;
            }
        } else if s.len() > 1 {
            h.r = &s;
            println!("{}", h.r);
        } else {
            let c2 = || s.len();
            println!("{}", h.r);
            take(s);
        }
        let s3 = 'blk: {
            if true { break 'blk String::from("hi"); }
            String::from("hey")
        };
        match s3.as_str() {
            "hi" | "ab" => {
                println!("{}", s3);
                let mut s4 = String::from("hi");
            }
            _ => {
                let s5 = id(s3);
                if s5.len() > 1 { return; }
            }
        }
    }
    let s6 = 'blk2: {
        if true { break 'blk2 String::from("rust"); }
        String::from("ab")
    };
}
