// #2020 control: the same shape over `v.iter()`, which base already drew
// right (MIR keeps the `None` arm in the loop's exit block there).
fn consume_once(v: Vec<i32>) {
    let s = String::from("a");
    for x in v.iter() {
        println!("{x}");
        drop(s);
        break;
    }
}
fn main() {
    consume_once(vec![1]);
}
