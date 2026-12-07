// CR18: a pattern written over several lines is labelled as one line,
// "Some(s)", not with the line breaks turned into spaces ("Some( s )").
fn main() {
    let o = Some(String::from("a"));
    match o {
        Some(
            s
        ) => println!("{}", s),
        None => {}
    }
}
