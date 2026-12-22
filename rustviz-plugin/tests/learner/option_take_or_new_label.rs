fn next_label(saved: &mut Option<String>, count: u32) -> String {
    if let Some(label) = saved.take() {
        return label;
    }
    let label = format!("item {count}");
    if count % 2 == 0 {
        *saved = Some(label.clone());
    }
    label
}

fn main() {
    let mut saved = None;
    for count in 1..4 {
        println!("{}", next_label(&mut saved, count));
    }
    println!("{saved:?}");
}
