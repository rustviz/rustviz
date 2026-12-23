fn pick(items: Box<Box<(String, String)>>, take: bool) -> Option<String> {
    if take { Some(items.1) } else { None }
}
