// nfix1 (Neon red team, p24 as written): `r` hands its loan to `r2`
// through `identity`; text's borrow doesn't end after r's last use.
fn append_bang(s: &mut String) {
    s.push('!');
}

fn identity<T>(x: T) -> T {
    x
}

pub fn reborrow_vs_generic_move(mut text: String) -> String {
    let r = &mut text;
    append_bang(r);
    r.push('?');
    let r2 = identity(r);
    r2.push('.');
    text
}
