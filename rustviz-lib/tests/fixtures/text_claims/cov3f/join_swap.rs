fn reset(x: &mut String) {
    x.clear();
}
fn one(flag: bool) -> usize {
    let p = String::from("a");
    let q = String::from("bb");
    let r = String::from("ccc");
    let mut out = p.clone();
    reset(&mut out);
    out.push('o');
    let mut spare = String::from("spare");
    std::mem::swap(&mut out, &mut spare);
    let selected = if flag {
        &p
    } else {
        &q
    };
    let pair = if flag {
        (&p, &q)
    } else {
        (&q, &r)
    };
    let held = if flag {
        Some(&p)
    } else {
        Some(&q)
    };
    let extra = String::from("xxx");
    let slots = vec![&p, &q, &extra];
    let item = slots[2];
    assert_eq!(item.len(), 3);
    drop(extra);
    let digits = [1, 2, 3];
    selected.len() + pair.0.len() + pair.1.len() + held.unwrap().len() + out.len() + digits[2]
}
fn check_release(fresh: String) {
    let mut text = String::from("old");
    let t = &mut text;
    t.push('!');
    let size = || t.len();
    for _ in 0..2 {
        assert_eq!(size(), 4);
    }
    assert_eq!(text, "old!");
    text = fresh;
    assert_eq!(text, "new");
}

fn main() {
    check_release(String::from("new"));
    let n = one(true);
    let mixed = [55, n, 91];
    let pair = (n, 37);
    let opt = Some(65);
    assert_eq!(mixed, [55, 13, 91]);
    assert_eq!(pair, (13, 37));
    assert_eq!(opt, Some(65));
    assert_eq!(one(false), 17);
}
