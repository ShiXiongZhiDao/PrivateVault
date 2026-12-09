#![forbid(unsafe_code)]

mod manager_mutation;
mod mutation;

pub use manager_mutation::{ManagerMutationReport, run_manager_mutation_suite};
pub use mutation::{MutationReport, run_mutation_suite};
