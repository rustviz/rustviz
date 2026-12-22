fn main() {
    let header = String::from("# Notes");
    let lines = vec!["buy milk", "", "call Ida"];
    let bullet = '-';
    let page = lines.iter().fold(header, |mut page, line| {
        if !line.is_empty() {
            page.push('\n');
            page.push(bullet);
            page.push_str(line);
        }
        page
    });
    println!("{page}");
    println!("{} lines", lines.len());
}
