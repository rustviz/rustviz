fn main() {
    let width = 4;
    let height = 5;
    let area = {
        let border = 1;
        let width = width + 2 * border;
        let height = height + 2 * border;
        width * height
    };
    println!("{} x {} with border: {}", width, height, area);

    let message = {
        let mut text = String::from("area");
        text.push_str(" = ");
        text.push_str(&area.to_string());
        text
    };
    println!("{}", message);
}
