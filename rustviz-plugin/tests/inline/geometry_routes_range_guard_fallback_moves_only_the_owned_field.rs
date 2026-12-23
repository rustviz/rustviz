fn route(req: (u16, String), allow_redirect: bool) -> String {
    match req {
        (code @ 300..=399, url) if allow_redirect && code != 304 => url,
        (code @ 300..=399, url) => format!("blocked-{code}:{url}"),
        (_, url) => url,
    }
}
