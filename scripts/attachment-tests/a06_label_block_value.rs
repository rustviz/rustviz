fn f(c: bool) -> String {
    let s = String::from("a");
    let r = 'b: {
        if c {
            break 'b s;
        }
        String::from("c")
    };
    r
}
fn main() { f(true); }
