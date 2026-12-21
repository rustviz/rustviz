// fx5: a place written as words ("the temporary created by the for loop over v", "the Some payload of o") keeps the words out of code font.
fn main() {
    let v = vec![1, 2, 3];
    for x in v {
        println!("{}", x);
    }
    let o = Some(String::from("a"));
    if let Some(s) = o {
        println!("{}", s);
    }
}
