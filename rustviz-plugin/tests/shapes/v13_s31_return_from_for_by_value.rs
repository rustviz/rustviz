// shape: loops: return of an owned element from inside a for loop.
// Found by ver13 (probes/shapes/s31_return_from_for_by_value.rs).
fn find_long(words: Vec<String>) -> Option<String> {
    for w in words {
        if w.len() > 3 {
            return Some(w);
        }
    }
    None
}

fn main() {
    let words = vec![String::from("hi"), String::from("hello")];
    let r = find_long(words);
    println!("{:?}", r);
}
