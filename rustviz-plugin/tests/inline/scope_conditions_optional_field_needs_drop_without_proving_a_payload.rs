struct Buffer(Option<String>);
fn f() {
    let data = Buffer(None);
    let tab = (None::<String>, 0_i32);
}
