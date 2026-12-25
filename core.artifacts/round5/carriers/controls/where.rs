fn see(_: Option<&String>) {}
fn alternatives(a: String, b: String, flag: bool) {
    let choice = if flag {
        let x = Some(&a);
        /* left */
        x
    } else {
        let y = Some(&b);
        /* right */
        y
    };
    /* alternatives */
    see(choice);
    /* after */
}
fn single(a: String, b: String, flag: bool) {
    let choice = if flag { Some(&a) } else { Some(&a) };
    /* same */
    see(choice);
}
fn optional(a: String, b: String, flag: bool) {
    let choice = if flag { Some(&a) } else { None };
    /* optional */
    see(choice);
}
fn joined(a: String, b: String) {
    let choice = Some(&a).or_else(|| Some(&b));
    /* together */
    see(choice);
}
