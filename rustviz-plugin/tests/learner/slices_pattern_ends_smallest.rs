fn main() {
    let mut names = [String::from("Zoe"), String::from("Abe"), String::from("Mo")];
    let [first, .., last] = &mut names;
    std::mem::swap(first, last);
    println!("{names:?}");
}
