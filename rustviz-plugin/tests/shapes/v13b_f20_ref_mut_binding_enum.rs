// shape: patterns: ref mut / ref arms, then a by-value if let.
// Found by ver13b (probes/fresh/f20_ref_mut_binding_enum.rs).
enum Msg {
    Text(String),
    Count(u32),
}
fn main() {
    let mut msg = Msg::Text(String::from("hi"));
    match msg {
        Msg::Text(ref mut s) => s.push('!'),
        Msg::Count(ref mut n) => *n += 1,
    }
    if let Msg::Text(ref s) = msg {
        println!("{s}");
    }
    let moved = msg;
    if let Msg::Text(s) = moved {
        println!("{}", s.len());
    }
}
