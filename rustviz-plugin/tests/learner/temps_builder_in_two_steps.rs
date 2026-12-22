// Fixed error[E0716]: temporary value dropped while borrowed
struct Query {
    parts: Vec<String>,
}

impl Query {
    fn new() -> Query {
        Query { parts: Vec::new() }
    }

    fn only(&mut self, rule: &str) -> &mut Query {
        self.parts.push(rule.to_string());
        self
    }
}

fn main() {
    let mut query = Query::new();
    query.only("age > 5");
    let by_city = true;
    if by_city {
        query.only("city = Oslo").only("open");
    }
    println!("{}", query.parts.join(" and "));
}
