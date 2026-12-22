struct Celsius(f64);
struct Fahrenheit(f64);
impl From<Celsius> for Fahrenheit {
    fn from(c: Celsius) -> Self {
        Fahrenheit(c.0 * 9.0 / 5.0 + 32.0)
    }
}
struct Report {
    city: String,
    temp: Fahrenheit,
}
impl From<(&str, Celsius)> for Report {
    fn from((city, temp): (&str, Celsius)) -> Self {
        Report { city: city.into(), temp: temp.into() }
    }
}
fn main() {
    let today = Celsius(21.5);
    let report = Report::from(("Oslo", today));
    let Report { city, temp } = report;
    println!("{city}: {}", temp.0);
}
