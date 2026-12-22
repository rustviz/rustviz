fn main() {
    let lines = ["", "title: Emma", "title: Dune"];
    let mut title: Option<String> = None;
    for line in lines {
        let Some(text) = line.strip_prefix("title: ") else {
            continue;
        };
        let kept = title.get_or_insert_with(|| text.to_string());
        println!("{text} vs {kept}");
        kept.push('*');
    }
    println!("{title:?}");
}
