fn write(mut o: Option<String>, flag: bool) -> Option<String> {
    if flag {
        o.as_mut()?.push('!');
    }
    o
}
