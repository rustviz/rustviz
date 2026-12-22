// Fixed error[E0381]: used binding `shortest` is possibly-uninitialized
fn main() {
    let words = vec!["plum", "fig", "apricot"];
    let mut shortest = words[0];
    let mut list = String::new();
    for word in &words {
        if word.len() < shortest.len() {
            shortest = word;
        }
        list += word;
        list += " ";
    }
    println!("{shortest} from {list}");
}
