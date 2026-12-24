//! The kernel's own files.
#[path = "../../../kernel/src/fs/diskfs.rs"] pub mod diskfs;
#[path = "../../../kernel/src/fs/ext2.rs"] pub mod ext2;
#[path = "../../../kernel/src/fs/ntfs.rs"] pub mod ntfs;
pub mod file {
    pub fn random_bytes(b: &mut [u8]) { for (i, x) in b.iter_mut().enumerate() { *x = (i as u8).wrapping_mul(37) ^ 0x5a; } }
}
