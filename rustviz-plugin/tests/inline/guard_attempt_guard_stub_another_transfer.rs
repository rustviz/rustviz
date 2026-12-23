fn f(s: Result<String, String>) {
    let x = match s {
        Ok(x) if x.len() != 0 => x,
        Ok(mut x) | Err(mut x) => {
            x.push('!');
            x
        }
    };
    drop(x);
}
