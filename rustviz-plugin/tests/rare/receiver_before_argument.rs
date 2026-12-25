// "f moves to the temporary closure." The argument may return
// before f is called. The temporary then has its own drop.
fn take(s: String, arg: Option<()>) -> Option<String> {
    let f = move |()| s;
    let result = f(arg?);
    Some(result)
}
fn main() {}
