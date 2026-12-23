//! Pure logic for Math Drill: problem generation, scoring and the quiz state
//! machine. No Xous dependencies.

pub mod digits;
pub mod drill;
pub mod facts;
pub mod problems;
pub mod scoring;

pub use drill::{Answered, Drill, Field, Input, Outcome, Screen, FEEDBACK_MS, MISS_FEEDBACK_MS, PROBLEMS_PER_SESSION};
pub use facts::{Facts, Table};
pub use problems::{Difficulty, Mode, Operation, Problem};
pub use scoring::{Best, Improved, LoadError, Saved};
