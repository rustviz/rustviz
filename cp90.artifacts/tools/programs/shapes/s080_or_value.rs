fn main() {
    let mut cities = vec!["Rome", "Oslo"];
    let first = &cities[0];
    let known = first.len() == 3 || first.starts_with('R');
    cities.push("Kyiv");
    println!("{known} {cities:?}");
}
