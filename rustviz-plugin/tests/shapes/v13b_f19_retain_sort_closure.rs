// shape: closures: retain / sort_by_key with a captured String.
// Found by ver13b (probes/fresh/f19_retain_sort_closure.rs).
fn main() {
    let banned = String::from("bad");
    let mut words = vec![String::from("good"), String::from("bad"), String::from("ok")];
    words.retain(|w| *w != banned);
    words.sort_by_key(|w| w.len());
    let min = words.first().cloned();
    println!("{:?} {:?} {banned}", words, min);
}
