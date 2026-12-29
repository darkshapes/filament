// SPDX-License-Identifier: blessing
//! Domain-separated BLAKE3 fingerprinting for the filament workspace.
//!
//! Every fingerprint is the full 64-char BLAKE3 hex digest of
//! `<domain bytes> ‖ <content bytes>`, where the domain tag separates
//! key-space so identical bytes under different domains never collide.
//! Tags are `"<prefix>:<purpose>:v<n>:"` (e.g. `"fila:file:v1:"`).
//! Truncation and display prefixes stay at the call site.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

const STREAM_CHUNK_SIZE: usize = 64 * 1024; // 64 KB buffer

/// Hash raw bytes under a domain tag: tag must end in `":v<n>:"` (e.g. `"fila:file:v1:"`).
pub fn hash_bytes(domain: &str, bytes: &[u8]) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    hasher.update(bytes);
    hasher.finalize().to_hex().to_string()
}

/// Streaming file fingerprint (64 KB buffer; never loads whole files into memory).
pub fn hash_file(domain: &str, path: &Path) -> std::io::Result<String> {
    let file = File::open(path)?;
    let mut reader = BufReader::with_capacity(STREAM_CHUNK_SIZE, file);
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain.as_bytes());
    let mut buffer = [0u8; STREAM_CHUNK_SIZE];

    loop {
        let bytes_read = reader.read(&mut buffer)?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    Ok(hasher.finalize().to_hex().to_string())
}

/// Stable identifier for a canonicalized path: the full digest of the domain
/// tag followed by the path's canonicalized string form (Windows separators
/// normalized to `/`, so the same path hashes identically across platforms).
/// Falls back to the path as given when canonicalization fails.
pub fn path_id(domain: &str, path: &Path) -> String {
    let canonical = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let mut text = canonical.to_string_lossy().into_owned();
    if cfg!(windows) {
        // `\` and `/` are interchangeable separators on Windows; normalize so
        // both spellings of the same path produce the same id. On Unix a
        // backslash is a legal filename character and must be preserved.
        text = text.replace('\\', "/");
    }
    hash_bytes(domain, text.as_bytes())
}

pub mod schema;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_bytes_known_vector() {
        // blake3(b"fila:file:v1:" || b"abc"), verified against an independent probe binary.
        assert_eq!(
            hash_bytes("fila:file:v1:", b"abc"),
            "a1d41298f0e0f288bd20fe292805722fd2275633e4f49663df41a5c369451848"
        );
    }

    #[test]
    fn hash_file_matches_hash_bytes_for_small_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("small.txt");
        std::fs::write(&path, b"hello fila-hash").unwrap();

        assert_eq!(
            hash_file("fila:file:v1:", &path).unwrap(),
            hash_bytes("fila:file:v1:", b"hello fila-hash")
        );
    }

    #[test]
    fn hash_file_streaming_matches_oneshot_multi_chunk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("multi.bin");
        // 3x the 64 KB buffer, plus a partial chunk.
        let data: Vec<u8> = (0..(3 * STREAM_CHUNK_SIZE + 1234))
            .map(|i| (i % 251) as u8)
            .collect();
        std::fs::write(&path, &data).unwrap();

        assert_eq!(
            hash_file("fila:file:v1:", &path).unwrap(),
            hash_bytes("fila:file:v1:", &data)
        );
    }

    #[test]
    fn empty_file_hash_is_domain_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.txt");
        std::fs::write(&path, b"").unwrap();

        assert_eq!(
            hash_file("fila:file:v1:", &path).unwrap(),
            hash_bytes("fila:file:v1:", b"")
        );
    }

    #[test]
    fn domain_separation() {
        let bytes = b"same content";
        assert_ne!(
            hash_bytes("fila:file:v1:", bytes),
            hash_bytes("fila:chunk:v1:", bytes)
        );
        assert_ne!(
            hash_bytes("fila:file:v1:", bytes),
            hash_bytes("fila:file:v2:", bytes)
        );
    }

    #[test]
    fn repeated_calls_are_deterministic() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("det.txt");
        std::fs::write(&path, b"determinism").unwrap();

        let first = hash_file("fila:file:v1:", &path).unwrap();
        for _ in 0..5 {
            assert_eq!(hash_file("fila:file:v1:", &path).unwrap(), first);
            assert_eq!(hash_bytes("fila:file:v1:", b"determinism"), first);
        }
    }

    #[test]
    fn output_is_64_char_hex() {
        for hash in [
            hash_bytes("fila:file:v1:", b""),
            hash_bytes("fila:sym:v1:", b"anything"),
        ] {
            assert_eq!(hash.len(), 64);
            assert!(hash.chars().all(|c| c.is_ascii_hexdigit()));
        }
    }

    #[test]
    fn path_id_is_deterministic_and_domain_separated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("some/file.rs");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"").unwrap();

        let id1 = path_id("fila:store:v1:", &path);
        assert_eq!(id1, path_id("fila:store:v1:", &path));
        assert_ne!(id1, path_id("fila:file:v1:", &path));
    }

    #[test]
    fn path_id_ignores_separator_style() {
        // On Windows `Path` splits on `\`, so backslash and forward-slash
        // spellings of the same path normalize to the same string.
        // On Unix a `\` is an ordinary filename character, so the two
        // spellings are different paths and must hash differently.
        if cfg!(windows) {
            assert_eq!(
                path_id("fila:sym:v1:", Path::new("src\\auth\\service.rs")),
                path_id("fila:sym:v1:", Path::new("src/auth/service.rs"))
            );
        } else {
            assert_ne!(
                path_id("fila:sym:v1:", Path::new("src\\auth\\service.rs")),
                path_id("fila:sym:v1:", Path::new("src/auth/service.rs"))
            );
        }
    }

    #[test]
    fn path_id_of_canonical_and_relative_same_file_match() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file.txt");
        std::fs::write(&path, b"x").unwrap();
        let canonical = path.canonicalize().unwrap();

        assert_eq!(
            path_id("fila:store:v1:", &path),
            path_id("fila:store:v1:", &canonical)
        );
    }
}
