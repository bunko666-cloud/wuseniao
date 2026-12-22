use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsnError(pub String);

impl WsnError {
    pub fn invalid(msg: impl Into<String>) -> Self {
        Self(msg.into())
    }
}

impl fmt::Display for WsnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WsnError {}

pub type WsnResult<T> = Result<T, WsnError>;
