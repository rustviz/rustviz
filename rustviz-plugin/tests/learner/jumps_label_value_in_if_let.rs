fn main() {
    let config = String::from("color=blue");
    let color = 'found: {
        if let Some((_, value)) = config.split_once('=') {
            break 'found value.to_string();
        }
        String::from("grey")
    };
    println!("{color} from {config}");
}
