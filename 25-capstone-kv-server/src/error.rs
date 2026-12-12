use std::error::Error;
use std::fmt;
use std::io;

/// Structured Error ประจำระบบ KV Server (บท 21)
#[derive(Debug)]
pub enum ServerError {
    Io(io::Error),
    Protocol(String),
    PoolClosed,
}

impl fmt::Display for ServerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ServerError::Io(e) => write!(f, "I/O error: {e}"),
            ServerError::Protocol(msg) => write!(f, "protocol error: {msg}"),
            ServerError::PoolClosed => write!(f, "thread pool has been shut down"),
        }
    }
}

impl Error for ServerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            ServerError::Io(e) => Some(e),
            ServerError::Protocol(_) | ServerError::PoolClosed => None,
        }
    }
}

impl From<io::Error> for ServerError {
    fn from(err: io::Error) -> Self {
        ServerError::Io(err)
    }
}
