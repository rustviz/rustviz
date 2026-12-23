fn main() {
    let limit = 30;
    let mut primes = Vec::new();

    'candidates: for number in 2..=limit {
        for prime in &primes {
            if number % prime == 0 {
                continue 'candidates;
            }
        }
        primes.push(number);
    }

    println!("Primes up to {}: {:?}", limit, primes);
}
