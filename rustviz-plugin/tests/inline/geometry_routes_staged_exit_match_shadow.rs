fn run(arg: Option<String>,other:String, g:bool) {
    let x = match arg {
        Some(x) => x,
        None => {
            drop(other);
            return;
        }
    };
    drop(x);
}
