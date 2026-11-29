fn take_gen<T>(_t: T) {}

fn id<T>(t: T) -> T {
    t
}

fn len_of(s: &String) -> usize {
    s.len()
}

fn mut_gen<T>(_t: &mut T) {}

fn wrap_mut<'a>(s: &'a mut String) -> &'a mut String {
    s
}

fn maybe(s: String) -> Option<String> {
    Some(s)
}

fn run(mut s: String, m: &mut String, flag: bool) -> Option<usize> {
    let mut s2 = s;
    let o = Some(String::from("hi"));
    len_of(&s2);
    'blk: {
        s2.clear();
        let r = o.as_ref().unwrap();
        if flag { break 'blk; }
        let m2 = m;
        if r.is_empty() && let Some(x3) = &o && x3.len() > 1 {
            let m3 = wrap_mut(&mut s2);
        } else {
            mut_gen(&mut s2);
        }
    }
    println!("{:?}", o);
    let mut o2: Option<String> = None;
    let s3 = maybe(id(s2))?;
    let s4 = match o2 {
        Some(y) => y,
        None => String::new(),
    };
    let s5 = s4;
    take_gen(&s3);
    Some(s5.len())
}
