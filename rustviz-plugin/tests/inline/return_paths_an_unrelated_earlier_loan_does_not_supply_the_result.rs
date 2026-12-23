fn observe<'a>(seen: &'a mut String, other: &'a mut String) -> &'a mut String {
    let scratch = &mut *seen;
    scratch.clear();
    other
}
fn mirror<'a>(s: &'a mut String) -> &'a mut String {
    s
}
fn note(comment: &mut String) {
    let tmp = mirror(comment);
    tmp.clear();
}
