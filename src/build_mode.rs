use serde::Serialize;

#[derive(Debug, Copy, Clone, Serialize, Eq, PartialEq)]
pub enum BuildMode {
    Optimized,
    Normal,
}
