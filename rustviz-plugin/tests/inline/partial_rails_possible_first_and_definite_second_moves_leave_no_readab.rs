fn run(a: bool, b: bool, x: Option<Result<String,String>>, y: Option<Result<String,String>>) -> Option<Result<String,String>> {
    let pair = (x?, y?);
    if !b {
        let mut slot = Some(pair.0); drop(slot.take());
    }
    Some(pair.1)
}
