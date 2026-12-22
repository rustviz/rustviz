fn main() {
    let names = [
        String::from("Ana"),
        String::from("Bo"),
        String::from("Cy"),
    ];
    let [first, _, last] = names;
    println!("first {first}");
    let pair = (first, last);
    let (ref a, ref b) = pair;
    println!("{a} and {b}");
    let (winner, _) = pair;
    println!("winner {winner}");
}
