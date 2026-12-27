use criterion::{criterion_group, criterion_main, Criterion};
use std::hint::black_box;
fn parse(c: &mut Criterion) {
    c.bench_function("normalize phone", |b| {
        b.iter(|| twc_domain::Phone::parse(black_box("+1 202-555-0100")))
    });
}
criterion_group!(benches, parse);
criterion_main!(benches);
