fn split(boxed: Box<Box<(String, String)>>, quit: bool) -> String {
    if quit {
        return boxed.0;
    }
    boxed.1
}
