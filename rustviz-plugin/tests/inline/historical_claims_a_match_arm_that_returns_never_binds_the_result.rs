fn route(code: u16, force: bool, msg: String) -> String {
    let tag = match code {
        200..=299 if force => return format!("forced:{msg}"),
        200..=299 => "ok",
        _ => "other",
    };
    format!("{tag}:{msg}")
}
