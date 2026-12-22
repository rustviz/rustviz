fn clean(text: String) -> Result<String, String> {
    if text.contains('<') {
        return Err(format!("no tags please: {text}"));
    }
    Ok(text.trim().to_string())
}

fn cut(mut text: String, max: usize) -> Result<String, String> {
    if max == 0 {
        return Err(text);
    }
    text.truncate(max);
    Ok(text)
}

fn post(title: String, body: String) -> Result<String, String> {
    let body = clean(body)?;
    let title = cut(clean(title)?, 5)?;
    Ok(format!("{title}: {body}"))
}

fn main() {
    let first = post(String::from(" Holiday "), String::from("sun "));
    let second = post(String::from("Work"), String::from("<b>"));
    println!("{first:?}");
    println!("{second:?}");
}
