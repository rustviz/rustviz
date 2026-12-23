struct Holder<'a> { field: &'a String }
fn f(mut left: String, right: String) {
    let mut holder = Holder {
        field: &left
    };
    holder.field = &right;
    let n = holder.field.len();
    left.push('!');
}
