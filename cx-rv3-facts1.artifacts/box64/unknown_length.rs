struct Token;
impl Drop for Token {
    fn drop(&mut self) {}
}

fn array<const N: usize>(array: Box<[Token; N]>, take: bool) {
    if take {
        let _a = *array;
    }
}

