fn absent(flag: bool) {
    let b: Box<String>;
    if flag {
        b = Box::new(String::new());
        drop(*b);
    }
}
fn absent_or_given(flag: bool, c: bool) {
    let b: Box<String>;
    if flag {
        b = Box::new(String::new());
        if c { drop(b); } else { drop(*b); }
    }
}
fn absent_or_reset(flag: bool) {
    let mut b: Box<String>;
    if flag {
        b = Box::new(String::new());
        drop(*b);
    }
    b = Box::new(String::new());
    drop(b);
}
fn maybe_partial(flag: bool) {
    let b: Box<(String,String)>;
    if flag {
        b = Box::new((String::new(),String::new()));
        drop(b.0);
    }
}
fn empty_or_moved_away(b: Box<String>, flag: bool) {
    if flag { drop(*b); } else { drop(b); }
}
fn whole(x: Box<String>, flag: bool) {
    if flag { drop(x); }
}
