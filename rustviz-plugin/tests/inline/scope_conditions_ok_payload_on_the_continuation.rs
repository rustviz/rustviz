fn test(a: Result<String, ()>, b: Result<bool, ()>) -> Result<usize, ()> {
    if let Ok(s) = a && b? {
        Ok(1)
    } else {
        Err(())
    }
}
