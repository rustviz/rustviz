fn f(text: String) {
    let r = text.as_str();
    println!("{r}");
    let kept = r;
    println!("{kept}");
    drop(text);
}
