fn describe(&(ref name, (width, height)): &(String, (u32, u32))) -> String {
    if width == height {
        return format!("{name} is square");
    }
    format!("{name}: {width}x{height}")
}

fn main() {
    let window = (String::from("main"), (80, 24));
    println!("{}", describe(&window));
    let ((title, (width, _)), visible) = (window, true);
    if visible {
        println!("{title} {width}");
    }
}
