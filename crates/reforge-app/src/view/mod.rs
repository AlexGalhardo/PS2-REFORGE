//! Presentation logic with no Slint types (EPIC-008 D-7): rows, search, filters, sort, words,
//! text sanitising, the log ring and elapsed time. Anything that decides a library or job
//! fact stays in `reforgeon-core`.

pub mod detail;
pub mod jobs;
pub mod library;
pub mod settings;
pub mod text;
