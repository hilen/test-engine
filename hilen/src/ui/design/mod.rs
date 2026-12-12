//! The reader of designs: views built while the app runs from Rust lines,
//! the same `add_view`, `place()` and setter calls as app code, with no
//! build. See docs/design.md.

mod files;
mod placer;
mod registry;
mod run;
mod source;
#[cfg(test)]
mod tests;
mod value;

pub use files::{add_design_file, design_files};
pub use registry::{DesignTarget, arity, register_call, register_event, register_static, register_view};
pub use run::build_design;
pub use source::DesignError;
pub use value::{DesignClosure, Fresh, FromValue, IntoValue, Value, closure_of};
