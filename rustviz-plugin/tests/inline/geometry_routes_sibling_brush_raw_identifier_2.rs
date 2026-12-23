fn blocks(first:String,second:String) {
    {
        let mut name = first;
        name.clear();
        drop(name);
    }
    {
        let name = second;
        drop(name);
    }
}
fn alternates(a:Result<String,String>, b: Option<String>) {
    match a {
        Ok(name) | Err(name) => {
            drop(name);
        }
    }
    if let Some(mut name) = b {
        name.clear();
    }
}
