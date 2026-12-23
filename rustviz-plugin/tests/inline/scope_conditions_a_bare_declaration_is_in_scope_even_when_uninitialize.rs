fn later(check: Option<usize>) -> Option<usize> {
    let token = {
        let count = check?;
        if count == 0 {
            return None;
        }
        count
    };
    Some(token)
}
