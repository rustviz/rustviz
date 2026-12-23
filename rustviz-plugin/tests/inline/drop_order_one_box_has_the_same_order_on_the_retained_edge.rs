fn pick(item: Box<String>, take: bool) {
    if take { drop(*item) }
}
