fn take(mut next: impl FnMut() -> Result<String, String>, flag: bool) {
    while let Ok(s) =
        next()
    {
        if flag { break; }
        let _ = s.len();
    }
}

fn borrow(mut next: impl FnMut() -> Result<String, String>, flag: bool) {
    while let Ok(ref s) =
        next()
    {
        if flag { break; }
        let _ = s.len();
    }
}
