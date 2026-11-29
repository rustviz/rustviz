fn make() -> String {
    String::from("made")
}

fn len_of(s: &String) -> usize {
    s.len()
}

fn first<'a>(s: &'a String) -> &'a str {
    s.as_str()
}

fn maybe(s: String) -> Option<String> {
    Some(s)
}

fn main() {
    let s = make();
    let s2 = String::from("x");
    let mut b = Box::new(String::from("rust"));
    let x = first(&s);
    'blk: {
        let Some(x2) = maybe(s) else {
            return;
        };
        if x2.len() > 1 { break 'blk; }
        println!("{}", x2);
    }
    let mut s3 = String::from("abc");
    let m = &mut s3;
    len_of(&s2);
    b = Box::new(s3);
    'blk2: {
        if b.len() > 2 { break 'blk2; }
        s3 = s2;
        let mut b2 = Box::new(*b);
    }
}
