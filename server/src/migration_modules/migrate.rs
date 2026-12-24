// The migration from the database schema with hash
// fdd94b4a33625f6938b6039b6c1cc71923b1a6f73167d274af8af7626bc1a0d1.
//
// `spacetime migrate generate` wrote this file once, and won't overwrite it.
// The tables it reads from are declared in `mod dropped` of the parent module,
// which is generated anew whenever the migration is.

// Both source fingerprints have exactly the same dropped equipment schema.
include!("../migration_1ed2fdcc0e69ab2e/migrate.rs");
