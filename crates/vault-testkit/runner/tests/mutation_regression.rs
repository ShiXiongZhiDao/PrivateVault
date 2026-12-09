use vault_mutation_runner::{run_manager_mutation_suite, run_mutation_suite};

#[test]
fn malformed_container_regressions_pass() {
    let report = run_mutation_suite();
    assert!(report.passed(), "{}", report.failures.join("\n"));
    assert!(report.cases > 5_000);
    assert_eq!(
        report.cases,
        report.structurally_accepted + report.rejected + report.length_checks
    );
}

#[test]
fn manager_format_mutations_pass() {
    let report = run_manager_mutation_suite();
    assert!(report.passed(), "{}", report.failures.join("\n"));
    assert!(report.cases > 800);
    assert_eq!(report.cases, report.accepted + report.rejected);
}
