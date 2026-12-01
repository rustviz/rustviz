fn read_on_one_path(flag: bool) {
    let mut text = String::from("text");
    let view = &text;
    if flag {
        std::hint::black_box(view);
    }
    text.push('!');
}
