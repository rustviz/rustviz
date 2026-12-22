struct Query {
    table: String,
    limit: Option<u32>,
}

impl Query {
    fn new(table: &str) -> Self {
        Query { table: table.to_string(), limit: None }
    }
    fn limit(mut self, n: u32) -> Self {
        self.limit = Some(n);
        self
    }
}

fn main() {
    let small = true;
    let query = Query::new("users");
    let query = if small { query.limit(5) } else { query };
    println!("{} {:?}", query.table, query.limit);
}
