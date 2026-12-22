fn main() {
    let config = String::from("color=blue");
    let fallback = String::from("grey");
    let color = 'found: {
        if config.is_empty() {
            break 'found fallback;
        }
        if let Some((_, value)) = config.split_once('=') {
            break 'found value.to_string();
        }
        fallback
    };
    println!("{color} from {config}");
}
