use std::io;
use std::path::Path;

pub fn save(_dir: &Path, _version: &str, _bytes: &[u8]) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "updates are disabled in this fork",
    ))
}

pub fn load(_dir: &Path, _version: &str, _verify: impl Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    None
}

pub fn clear_old(_dir: &Path, _current: &str) {}

pub fn mark_attempt(_dir: &Path, _version: &str) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "updates are disabled in this fork",
    ))
}

pub fn clear_attempt(_dir: &Path) {}

pub fn failed_attempt(_dir: &Path, _current: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_store_refuses_writes_and_reads() {
        let dir = Path::new(".");
        assert!(save(dir, "1.0.0", b"data").is_err());
        assert!(mark_attempt(dir, "1.0.0").is_err());
        assert!(load(dir, "1.0.0", |_| true).is_none());
        assert!(failed_attempt(dir, "0.9.2").is_none());
    }
}
