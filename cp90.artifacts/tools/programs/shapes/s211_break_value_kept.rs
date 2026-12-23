fn collapse(mut text: String) -> String {
    let result = loop {
        let shorter = text.replace("  ", " ");
        if shorter == text {
            break shorter;
        }
        text = shorter;
    };
    println!("{result}");
    result
}
