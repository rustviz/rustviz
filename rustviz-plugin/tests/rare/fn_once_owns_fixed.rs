// A by-value call can take the String. "s isn’t mut" still applies,
// and "s moves to out" has no limit from a borrowed receiver.
fn main() {
    let s = String::from("abc");
    let take = move || {
        let out = s;
        out
    };
    let _ = take();
}
