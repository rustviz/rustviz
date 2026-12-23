fn main() {
    'a: for i in 0..2 {
        for j in 0..2 {
            if i + j > 1 { break 'a; }
        }
    }
}
