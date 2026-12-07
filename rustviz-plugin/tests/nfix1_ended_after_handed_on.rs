// nfix1: a holder that hands its loan on (a call's result, a move, a struct)
// isn't where the lender's borrow ends. rustc: each body compiles.
fn identity<T>(x: T) -> T {
    x
}

pub fn through_call(mut text: String) -> String {
    let r = &mut text;
    r.push('?');
    let r2 = identity(r);
    r2.push('.');
    text
}

pub fn moved_ref(mut text: String) -> String {
    let r = &mut text;
    r.push('?');
    let r2 = r;
    r2.push('.');
    text
}

pub struct Holder<'a> {
    pub part: &'a str,
}

pub fn stored(novel: String) -> usize {
    let first = novel.split('.').next().unwrap_or("");
    let h = Holder { part: first };
    let out = h.part;
    drop(h);
    out.len()
}
