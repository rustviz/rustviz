fn run(arg: Option<String>,other:String, g:bool) {
    let v = match arg {
        Some(x) => x.to_string(),
        None => {
            drop(other);
            return;
        }
    };
    drop(v);
}
