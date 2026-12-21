// shape: loops: a labeled loop that breaks with a value.
// Found by ver13 (probes/shapes/s07_labeled_break_value.rs).
fn main() {
    let words = vec![String::from("apple"), String::from("kiwi")];
    let mut i = 0;
    let found = 'search: loop {
        while i < words.len() {
            if words[i].len() < 5 {
                break 'search words[i].clone();
            }
            i += 1;
        }
        break String::from("none");
    };
    println!("{found} {}", words.len());
}
