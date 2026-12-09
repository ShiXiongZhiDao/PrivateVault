use vault_mutation_runner::{run_manager_mutation_suite, run_mutation_suite};

fn main() {
    let report = run_mutation_suite();
    println!(
        "cases={} api_calls={} structurally_accepted={} rejected={} length_checks={} failures={}",
        report.cases,
        report.api_calls,
        report.structurally_accepted,
        report.rejected,
        report.length_checks,
        report.failures.len()
    );
    for failure in &report.failures {
        eprintln!("{failure}");
    }
    let manager = run_manager_mutation_suite();
    println!(
        "manager_cases={} manager_api_calls={} manager_accepted={} manager_rejected={} manager_failures={}",
        manager.cases,
        manager.api_calls,
        manager.accepted,
        manager.rejected,
        manager.failures.len()
    );
    for failure in &manager.failures {
        eprintln!("{failure}");
    }
    if !report.passed() || !manager.passed() {
        std::process::exit(1);
    }
}
