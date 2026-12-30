mod files;
mod programs;
pub mod shared;

pub use files::{compare_files, same_content, CompareFilesIn};
pub use programs::{check_command, Comparer, Places, Program};
