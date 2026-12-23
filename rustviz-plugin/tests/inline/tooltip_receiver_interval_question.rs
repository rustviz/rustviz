fn write(mut o: Option<String>) -> Option<String> {
    o.as_mut()?.push('!');
    o
}
