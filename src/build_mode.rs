use std::fmt::Display;

use clap::ValueEnum;
use serde::Serialize;

#[derive(Debug, Copy, Clone, ValueEnum, Serialize, Eq, PartialEq)]
pub enum BuildMode {
    Optimized,
    Normal,
}

impl Display for BuildMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildMode::Optimized => write!(f, "optimized"),
            BuildMode::Normal => write!(f, "normal"),
        }
    }
}
