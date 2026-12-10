use std::hint::black_box;
use std::time::{Duration, Instant};

use lilia_core::json::{eval_filter_predicate, parse_expr, BinaryDoc, JitCompiler};
use lilia_core::numeric::approx_f64_usize;
use serde_json::json;

const DOC_COUNT: usize = 200_000;
const PREDICATE: &str = "($.price * 1.2 > 50.0) AND ($.status == 'paid')";
const RULE: &str =
    "================================================================================";

/// Builds `DOC_COUNT` synthetic documents with cycling prices and statuses.
fn generate_docs() -> Vec<BinaryDoc> {
    let statuses = ["paid", "pending", "refunded", "cancelled"];
    (0..DOC_COUNT)
        .map(|i| {
            BinaryDoc::from_json_value(&json!({
                "id": i,
                "price": approx_f64_usize(i % 100) * 1.5,
                "status": statuses[i % statuses.len()],
                "active": true,
            }))
            .expect("synthetic document encodes")
        })
        .collect()
}

/// Prints one scan's latency, throughput and speedup over `baseline`.
fn report(label: &str, elapsed: Duration, matches: usize, baseline: Option<Duration>) {
    let docs = approx_f64_usize(DOC_COUNT);
    let ns_per_doc = elapsed.as_secs_f64() * 1e9 / docs;
    let throughput = docs / elapsed.as_secs_f64() / 1_000_000.0;
    println!(
        "{label}: {elapsed:.2?} total | {ns_per_doc:.1} ns/doc | {throughput:.2} M docs/sec | matched: {matches}"
    );
    if let Some(baseline) = baseline {
        let speedup = baseline.as_secs_f64() / elapsed.as_secs_f64();
        println!("Speedup vs AST Interpreter: {speedup:.2}x");
    }
}

/// Times `scan`, returning its match count and duration.
fn timed(scan: impl FnOnce() -> usize) -> (usize, Duration) {
    let start = Instant::now();
    let matches = scan();
    (matches, start.elapsed())
}

fn main() {
    println!("{RULE}");
    println!(" LiliaDB Cranelift Native Query Compilation Benchmark");
    println!(" Target: 200,000 documents | Predicate: {PREDICATE}");
    println!("{RULE}\n");

    println!("Generating {DOC_COUNT} synthetic BinaryDoc records...");
    let gen_start = Instant::now();
    let docs = generate_docs();
    let doc_refs: Vec<&BinaryDoc> = docs.iter().collect();
    println!("Generated in {:.2?}\n", gen_start.elapsed());

    let expr = parse_expr(PREDICATE).expect("benchmark predicate parses");

    // 1. Compilation latency
    println!("--- 1. Compilation Latency ---");
    let comp_start = Instant::now();
    let jit = JitCompiler::new().expect("JIT compiler creation");
    let compiled = jit.compile(&expr).expect("compile expression");
    let comp_elapsed = comp_start.elapsed();
    println!(
        "Cranelift JIT compilation time: {comp_elapsed:.2?} (~{} µs)\n",
        comp_elapsed.as_micros()
    );

    // 2. Interpreted AST scan
    println!("--- 2. Baseline: Interpreted AST Scan ---");
    let (ast_matches, ast_elapsed) = timed(|| {
        docs.iter()
            .filter(|doc| eval_filter_predicate(&expr, doc))
            .count()
    });
    report("Interpreted AST", ast_elapsed, ast_matches, None);

    // Warm-up runs
    for _ in 0..2 {
        black_box(docs.iter().filter(|doc| compiled.eval(doc)).count());
    }

    // 3. JIT single-document loop
    println!("\n--- 3. Cranelift JIT (Single Document Loop) ---");
    let (single_matches, single_elapsed) =
        timed(|| docs.iter().filter(|doc| compiled.eval(doc)).count());
    report(
        "Cranelift JIT Single",
        single_elapsed,
        single_matches,
        Some(ast_elapsed),
    );

    // 4. JIT vectorized batch scan
    println!("\n--- 4. Cranelift JIT (Batch Vectorized Native Loop) ---");
    let mut batch_matches = Vec::with_capacity(DOC_COUNT);
    let (batch_count, batch_elapsed) = timed(|| {
        compiled.eval_batch(&doc_refs, &mut batch_matches);
        batch_matches.len()
    });
    report(
        "Cranelift JIT Batch",
        batch_elapsed,
        batch_count,
        Some(ast_elapsed),
    );

    // Parity verification
    assert_eq!(ast_matches, single_matches, "Parity check single failed");
    assert_eq!(ast_matches, batch_count, "Parity check batch failed");
    println!(
        "\n[OK] Parity verified: Exact same {ast_matches} documents matched across all modes."
    );
    println!("{RULE}");
}
