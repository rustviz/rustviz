// The closure owns prefix, but an FnMut call borrows the environment.
// "prefix can't be moved out through the closure." The counter can
// change even though this call cannot consume the environment.
fn counter(prefix: String) -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("{prefix}{n}")
    }
}
fn main() {}
