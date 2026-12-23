fn main() {
    let limit = 30;
    let mut primes = Vec::new();

    'candidates: for n in 2..=limit {
        for divisor in 2..n {
            if divisor * divisor > n {
                break;
            }
            if n % divisor == 0 {
                continue 'candidates;
            }
        }
        primes.push(n);
    }

    println!("Primes up to {}: {:?}", limit, primes);
}
