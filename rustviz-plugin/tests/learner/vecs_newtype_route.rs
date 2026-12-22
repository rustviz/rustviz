struct Meters(u32);
struct Route(Vec<Meters>);
impl Route {
    fn total(&self) -> Meters {
        let mut sum = 0;
        for Meters(m) in &self.0 {
            sum += m;
        }
        Meters(sum)
    }
    fn longest(&self) -> Option<&Meters> {
        self.0.iter().max_by_key(|m| m.0)
    }
}
fn main() {
    let mut route = Route(vec![Meters(400), Meters(1500)]);
    route.0.push(Meters(100));
    let Meters(total) = route.total();
    let Some(longest) = route.longest() else {
        return;
    };
    println!("{total} {}", longest.0);
}
