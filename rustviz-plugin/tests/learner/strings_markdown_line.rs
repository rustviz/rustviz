fn to_html(line: &str) -> String {
    if let Some(title) = line.strip_prefix("# ") {
        return format!("<h1>{title}</h1>");
    }
    match line.strip_prefix("- ") {
        Some(item) => {
            let mut html = String::from("<li>");
            html.push_str(item);
            html + "</li>"
        }
        None => line.to_string(),
    }
}

fn main() {
    let page = String::from("# Food\n- soup\nThe end");
    let mut html = String::new();
    for line in page.lines() {
        html.push_str(&to_html(line));
    }
    println!("{html}");
}
