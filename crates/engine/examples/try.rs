fn main() {
    let e = engine::Engine::from_frequency_list(include_str!("../../../data/en_freq.txt"));
    for q in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let s = e.suggest(&q, 9);
        println!("{q:>16} ({:>5}us) -> {}", t.elapsed().as_micros(), s.join(", "));
    }
}
