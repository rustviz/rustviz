#![allow(unused)]

fn same(p: &mut String) -> &mut String {
    p
}

fn first(p: &mut String) -> &str {
    &p[..1]
}

fn view(p: &String) -> &str {
    &p[..1]
}

fn select<'a>(open: bool, a: &'a mut String, b: &'a mut String) -> &'a mut String {
    if open { a } else { b }
}

fn stamped(word: &mut String, length: usize) -> &mut String {
    word
}

fn first_letter(word: &mut String, length: usize) -> &str {
    &word[..1]
}

fn ordinary(p: &mut String) {
    let q = &mut *p;
    q.push('!');
    p.clear();
}

fn returned(p: &mut String) {
    let q = same(p);
    q.push('!');
    p.clear();
}

fn by_hand(p: &mut String) {
    let q = same(&mut *p);
    q.push('!');
    p.clear();
}

fn a_view(p: &mut String) {
    let q = view(p);
    println!("{q}");
    p.clear();
}

fn the_first_line(p: &mut String) {
    let q = first(p);
    println!("{q}");
    p.clear();
}

fn your_title(mut title: String) {
    let p = &mut title;
    let q = same(p);
    q.push('!');
    p.clear();
    println!("{title}");
}

fn owned(mut title: String) {
    let p = &mut title;
    let q = view(p);
    println!("{q}");
    println!("{title}");
}

fn from_first(p: &mut String) {
    let q = stamped(p, p.len());
    q.push('!');
    p.clear();
}

fn older(p: &mut String) {
    let s = &*p;
    let q = stamped(p, s.len());
    q.push('!');
    p.clear();
}

fn later(p: &mut String) {
    let q = stamped(p, {
        let n = p.len();
        n
    });
    q.push('!');
    p.clear();
}

fn first_line(p: &mut String) {
    let q = first_letter(p, {
        let n = p.len();
        n
    });
    println!("{q}");
    p.clear();
}

fn from_one_side(p: &mut String, open: bool) {
    let q = stamped(p, if open { p.len() } else { 0 });
    q.push('!');
    p.clear();
}

fn late(mut a: String) {
    let q;
    {
        let p = &mut a;
        q = same(p);
    }
    q.push('!');
    println!("{a}");
}

fn late_read(mut a: String) {
    let q;
    {
        let p = &mut a;
        q = view(p);
    }
    println!("{q}");
    println!("{a}");
}

fn replaced(mut a: String, mut b: String) {
    let mut p = &mut a;
    let q = first(p);
    p = &mut b;
    println!("{q}");
    p.push('!');
    println!("{a}");
}

fn new_pointer(mut a: String, mut b: String) {
    let mut p = &mut a;
    let q = same(p);
    p = &mut b;
    q.push('!');
    p.push('!');
    println!("{a}");
}

fn chosen(open: bool, p: &mut String, r: &mut String) {
    let q = if open { same(p) } else { same(r) };
    q.push('!');
    p.clear();
    r.clear();
}

fn chosen_view(open: bool, p: &mut String, r: &mut String) {
    let q = if open { first(p) } else { view(r) };
    println!("{q}");
    p.clear();
    r.clear();
}

fn required(open: bool, p: &mut String, r: &mut String) {
    let q = select(open, p, r);
    q.push('!');
    p.clear();
    r.clear();
}

fn only_once(open: bool, p: &mut String) {
    let q = same(p);
    if open {
        q.push('!');
    } else {
        p.clear();
    }
    p.push('!');
}

fn unused(p: &mut String) {
    same(p);
    p.clear();
}

fn unused_view(p: &mut String) {
    first(p);
    p.clear();
}

fn read_after(p: &mut String) {
    let q = same(p);
    q.push('!');
    println!("{p}");
}

fn sent_on(p: &mut String) {
    let q = same(p);
    let r = same(q);
    r.push('!');
    p.clear();
}

fn shared_after(p: &mut String) {
    let q = same(p);
    let r = view(q);
    println!("{r}");
    p.clear();
}

fn many(mut a: String) {
    let p = &mut a;
    let q = same(p);
    let r = same(q);
    r.push('!');
    p.clear();
    println!("{a}");
}

fn local_loan(p: &mut String) {
    let q = same(p);
    let r = &*q;
    println!("{r}");
    p.clear();
}

fn changed(open: bool, p: &mut String) {
    let q = same(p);
    if open {
        p.push('!');
    } else {
        println!("{q}");
    }
}

fn only_read(open: bool, p: &mut String) {
    let q = first(p);
    if open {
        println!("{p}");
    } else {
        println!("{q}");
    }
}

fn while_deciding(open: bool, p: &mut String) {
    let q = same(p);
    let ok = open && q.is_empty();
    p.clear();
}

fn before_a_test(p: &mut String) {
    let q = first(p);
    if !q.is_empty() && q.len() > 1 {
        p.clear();
    }
}

fn a_print(p: &mut String) {
    println!("{}", first(p));
    p.clear();
}

fn assigned(p: &mut String) {
    let mut q = same(p);
    *q = String::from("hi");
    p.clear();
}
