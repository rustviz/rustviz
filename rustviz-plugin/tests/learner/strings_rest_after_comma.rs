fn main() {
    let line = String::from("pear,fig,plum");
    let mut fields: Vec<&str> = Vec::new();
    let mut rest = &line[..];
    while let Some(comma) = rest.find(',') {
        let field = &rest[..comma];
        fields.push(field);
        rest = &rest[comma + 1..];
    }
    fields.push(rest);
    println!("{fields:?}");
    drop(line);
}
