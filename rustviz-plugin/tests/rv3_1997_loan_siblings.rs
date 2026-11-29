struct Holder<'a> {
    r: &'a String,
}

fn downgrade(s: &mut String) -> &String {
    s
}

fn holder(s: &String) -> Holder<'_> {
    Holder { r: s }
}

fn retained_field() {
    let mut s = String::from("old");
    let t = String::from("new");
    let mut r = downgrade(&mut s);
    let h = holder(r);
    println!("{}", r);
    r = &t;
    println!("{}", h.r);
    println!("{}", r);
    s.push('!');
}

fn reborrow_branch(c: bool) {
    let mut b = Box::new(String::from("old"));
    let r = b.as_mut();
    if c {
        let child = &mut *r;
        child.push('!');
    } else { b.push('?');
    }
    b.push('.');
}
