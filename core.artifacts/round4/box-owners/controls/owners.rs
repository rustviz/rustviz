fn no_value(mut b: Box<String>, flag: bool) {
    drop(*b);
    if flag {
        b = Box::new(String::new());
        drop(b);
    }
    /* empty */
}
fn again(mut b: Box<String>, flag: bool) {
    drop(*b);
    if flag {
        b = Box::new(String::new());
    }
    /* maybe */
}
fn intact_or_gone(b: Box<String>, flag: bool) {
    if flag { drop(b); }
    /* intact_or_gone */
}
fn choice(mut b: Box<String>, flag: u8) {
    drop(*b);
    match flag {
        0 => { b = Box::new(String::new()); drop(b); }
        1 => { b = Box::new(String::new()); /* full */ }
        _ => {}
    }
    /* choice */
}
fn returns(mut b: Box<String>, flag: bool, alt: Box<String>) -> Box<String> {
    drop(*b);
    if flag {
        b = Box::new(String::new());
        return b;
    }
    alt
}
fn optional(flag: bool, c: bool) {
    let b: Box<String>;
    if flag {
        b = Box::new(String::new());
        if c { drop(*b); }
    }
    /* absent */
}
fn taken_instead(mut b: Box<String>, flag: bool, x: Box<String>) {
    if flag { drop(*b); } else { drop(b); }
    /* none */
    b = x;
    /* new */
}
