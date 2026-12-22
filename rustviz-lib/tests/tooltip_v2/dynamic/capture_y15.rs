fn main() {
    let word = Some("a");
    let show = move || println!("{word:?}");
    show();
}
