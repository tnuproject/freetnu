//! What a format has to know to be a file system here: files are numbers
//! ("inodes") with metadata and data, directories are lists that are written
//! whole, and nothing counts before `commit`. Reading it into the tree of
//! nodes, the page cache and writing back are the same for every format
//! (fs::diskroot).
use super::ext2;
use super::vfs::Times;
use alloc::string::String;
use alloc::vec::Vec;

pub type R<T> = Result<T, &'static str>;

/// Blocks of the device, all and free, files likewise (0: no fixed number).
pub struct Space { pub bs: u64, pub blocks: u64, pub free: u64, pub inodes: u64, pub free_inodes: u64 }

pub trait DiskFs: Send {
    fn dev(&self) -> usize;
    fn name(&self) -> &'static str;
    /// statfs's f_type
    fn magic(&self) -> i64;
    /// It can be read, but not changed without doing harm.
    fn read_only(&self) -> bool;
    fn root(&self) -> u32;
    fn meta(&mut self, ino: u32) -> R<ext2::Meta>;
    /// Names, numbers and types (ext2::FT_*), without "." and "..".
    fn read_dir(&mut self, ino: u32) -> R<Vec<(String, u32, u8)>>;
    /// The directory a directory is in (its "..").
    fn parent(&mut self, ino: u32) -> R<u32>;
    fn read_link(&mut self, ino: u32) -> R<String>;
    fn read_file(&mut self, ino: u32) -> R<Vec<u8>>;
    /// Pages from page `idx` on; zeros behind the end.
    fn read_pages(&mut self, ino: u32, idx: u64, buf: &mut [u8]) -> R<()>;
    /// Where the `n` pages from page `idx` on are on the device: (byte of the
    /// request, byte of the device, length). What is missing reads as zeros.
    /// None: only `read_pages` can read them.
    fn where_is(&mut self, _ino: u32, _idx: u64, _n: usize) -> Option<Vec<(usize, u64, usize)>> { None }
    /// Metadata of `ino` (and of what is in it) that has to be read first:
    /// (byte of the device, length) each. It is handed in with `have`, whatever
    /// happened. Empty: nothing, or this file system does not tell.
    fn missing(&mut self, _ino: u32) -> Vec<(u64, usize)> { Vec::new() }
    fn have(&mut self, _got: Vec<(u64, Vec<u8>)>) {}
    fn alloc_inode(&mut self, mode: u16, parent: u32) -> R<u32>;
    fn free_inode(&mut self, ino: u32) -> R<()>;
    /// All files without a name that are still in use, for the next mount.
    fn deleted(&mut self, _open: &[u32]) -> R<()> { Ok(()) }
    fn set_meta(&mut self, ino: u32, mode: u16, uid: u32, gid: u32, t: Times, links: u16) -> R<()>;
    /// The attributes of chattr, if this file system has them.
    fn set_flags(&mut self, _ino: u32, _fl: u32) -> R<()> { Ok(()) }
    fn has_flags(&self) -> bool { false }
    /// Where the blocks of a file from `at` on are: (byte in the file, on the
    /// disk, length, how: 0x800 not written yet), `max` pieces.
    fn places(&mut self, _ino: u32, _at: u64, _end: u64, _max: usize) -> R<Vec<(u64, u64, u64, u32)>> { Err("not here") }
    /// All of a file; what is before `from` is there already.
    fn write_file(&mut self, ino: u32, data: &[u8], from: usize) -> R<()>;
    /// Some pages of a file that is `size` bytes long now.
    /// (A page without data is a hole, where `holes` says so.)
    fn write_pages(&mut self, ino: u32, pages: &[(u64, &[u8])], size: u64) -> R<()>;
    /// The same for pages that are on the disk already, in a file whose size and
    /// places are too: only their contents. False: it is not such a file.
    fn overwrite(&mut self, _ino: u32, _pages: &[(u64, &[u8])], _size: u64) -> R<bool> { Ok(false) }
    fn holes(&self) -> bool { false }
    /// The room a file takes, in 512 bytes, if this file system tells.
    fn takes(&mut self, _ino: u32) -> Option<u64> { None }
    /// Room for the bytes [from, to) of a file, zeros where nothing is yet.
    fn reserve(&mut self, _ino: u32, _from: u64, _to: u64) -> R<()> { Ok(()) }
    fn write_link(&mut self, ino: u32, target: &str) -> R<()>;
    /// Pipes, sockets and devices have a place here (devices: major << 20 | minor).
    fn special(&self) -> bool { false }
    fn read_dev(&mut self, _ino: u32) -> R<u32> { Ok(0) }
    fn write_dev(&mut self, _ino: u32, _dev: u32) -> R<()> { Err("this file system has no devices") }
    fn write_dir(&mut self, ino: u32, parent: u32, entries: &[(String, u32, u8)]) -> R<()>;
    /// A directory that was not read has moved into `parent`: its "..", if this
    /// file system writes that into the directory itself.
    fn set_parent(&mut self, _ino: u32, _parent: u32) -> R<()> { Ok(()) }
    fn read_xattrs(&mut self, ino: u32) -> R<Vec<(String, Vec<u8>)>>;
    fn write_xattrs(&mut self, ino: u32, list: &[(String, Vec<u8>)]) -> R<()>;
    /// Where the pages of a file are, if the file can be used without the file
    /// system (swap): no holes, no page in two pieces.
    fn extents(&mut self, _ino: u32) -> R<Vec<crate::mm::swap::Extent>> { Err("this file system has no files for swap") }
    /// All changes until now reach the disk, or none.
    fn commit(&mut self) -> R<()>;
    /// The same in steps, for those who can wait without keeping others from
    /// the disk: begin (`last` is its number then), and ask until it has
    /// ended. File systems that cannot do that commit at once.
    fn begin(&mut self) -> R<()> { self.commit() }
    fn step(&mut self, _number: u64) -> Option<R<()>> { Some(Ok(())) }
    fn finish(&mut self) -> R<()> { Ok(()) }
    /// The number of the last commit; is it under way?
    fn last(&self) -> (u64, bool) { (0, false) }
    /// Nothing has changed for a moment: work that could wait.
    fn idle(&mut self) -> R<()> { Ok(()) }
    /// A little of the work that can wait; is there more?
    fn tend(&mut self) -> R<bool> { Ok(false) }
    /// Use that many blocks of a device that got longer.
    fn grow(&mut self, _blocks: u64) -> R<()> { Err("this file system cannot change its size while it is in use") }
    /// Pieces of at least `least` bytes of its `n`th part nobody uses, on the
    /// device: (byte, length). None: there is no such part.
    fn unused(&mut self, _n: u32, _least: u64) -> R<Option<Vec<(u64, u64)>>> { Err("not here") }
    /// The last use of it: everything in its place.
    fn settle(&mut self) -> R<()> { Ok(()) }
    /// Bytes of metadata waiting for that.
    fn pending(&self) -> usize;
    fn space(&mut self) -> Space;
    /// Lines "name=value" for tools.
    fn describe(&self) -> String;
}

impl DiskFs for ext2::Fs {
    fn dev(&self) -> usize { self.dev }
    fn name(&self) -> &'static str { self.kind() }
    fn magic(&self) -> i64 { 0xEF53 }
    fn read_only(&self) -> bool { self.ro }
    fn root(&self) -> u32 { ext2::ROOT_INO }
    fn meta(&mut self, ino: u32) -> R<ext2::Meta> { self.meta(ino) }
    fn read_dir(&mut self, ino: u32) -> R<Vec<(String, u32, u8)>> { self.read_dir(ino) }
    fn parent(&mut self, ino: u32) -> R<u32> { self.parent(ino) }
    fn read_link(&mut self, ino: u32) -> R<String> { self.read_link(ino) }
    fn read_file(&mut self, ino: u32) -> R<Vec<u8>> { self.read_file(ino) }
    fn read_pages(&mut self, ino: u32, idx: u64, buf: &mut [u8]) -> R<()> { self.read_pages(ino, idx, buf) }
    fn where_is(&mut self, ino: u32, idx: u64, n: usize) -> Option<Vec<(usize, u64, usize)>> { self.place(ino, idx, n) }
    fn missing(&mut self, ino: u32) -> Vec<(u64, usize)> { let bs = self.bs; ext2::Fs::missing(self, ino).into_iter().map(|b| (b as u64 * bs as u64, bs)).collect() }
    fn have(&mut self, got: Vec<(u64, Vec<u8>)>) { let bs = self.bs as u64; ext2::Fs::have(self, got.into_iter().map(|(at, d)| ((at / bs) as u32, d)).collect()) }
    fn alloc_inode(&mut self, mode: u16, parent: u32) -> R<u32> { self.alloc_inode(mode, parent) }
    fn free_inode(&mut self, ino: u32) -> R<()> { self.free_inode(ino) }
    fn deleted(&mut self, open: &[u32]) -> R<()> { self.deleted(open) }
    fn set_meta(&mut self, ino: u32, mode: u16, uid: u32, gid: u32, t: Times, links: u16) -> R<()> { self.set_meta(ino, mode, uid, gid, t, links) }
    fn set_flags(&mut self, ino: u32, fl: u32) -> R<()> { self.set_fl(ino, fl) }
    fn has_flags(&self) -> bool { true }
    fn places(&mut self, ino: u32, at: u64, end: u64, max: usize) -> R<Vec<(u64, u64, u64, u32)>> { self.places(ino, at, end, max) }
    fn write_file(&mut self, ino: u32, data: &[u8], from: usize) -> R<()> { self.write_file(ino, data, from) }
    fn write_pages(&mut self, ino: u32, pages: &[(u64, &[u8])], size: u64) -> R<()> { self.write_pages(ino, pages, size) }
    fn overwrite(&mut self, ino: u32, pages: &[(u64, &[u8])], size: u64) -> R<bool> { self.overwrite(ino, pages, size) }
    fn holes(&self) -> bool { true }
    fn unused(&mut self, n: u32, least: u64) -> R<Option<Vec<(u64, u64)>>> { ext2::Fs::unused(self, n, least) }
    fn takes(&mut self, ino: u32) -> Option<u64> { ext2::Fs::takes(self, ino) }
    fn reserve(&mut self, ino: u32, from: u64, to: u64) -> R<()> { ext2::Fs::reserve(self, ino, from, to) }
    fn write_link(&mut self, ino: u32, target: &str) -> R<()> { self.write_link(ino, target) }
    fn special(&self) -> bool { true }
    fn read_dev(&mut self, ino: u32) -> R<u32> { ext2::Fs::read_dev(self, ino) }
    fn write_dev(&mut self, ino: u32, dev: u32) -> R<()> { ext2::Fs::write_dev(self, ino, dev) }
    fn write_dir(&mut self, ino: u32, parent: u32, entries: &[(String, u32, u8)]) -> R<()> { self.write_dir(ino, parent, entries) }
    fn set_parent(&mut self, ino: u32, parent: u32) -> R<()> { self.set_parent(ino, parent) }
    fn read_xattrs(&mut self, ino: u32) -> R<Vec<(String, Vec<u8>)>> { self.read_xattrs(ino) }
    fn write_xattrs(&mut self, ino: u32, list: &[(String, Vec<u8>)]) -> R<()> { self.write_xattrs(ino, list) }
    fn extents(&mut self, ino: u32) -> R<Vec<crate::mm::swap::Extent>> { self.extents(ino) }
    fn commit(&mut self) -> R<()> { self.commit() }
    fn begin(&mut self) -> R<()> { self.begin() }
    fn step(&mut self, number: u64) -> Option<R<()>> { self.step(number) }
    fn finish(&mut self) -> R<()> { self.finish() }
    fn grow(&mut self, blocks: u64) -> R<()> { ext2::Fs::grow(self, blocks) }
    fn last(&self) -> (u64, bool) { self.last() }
    fn idle(&mut self) -> R<()> { self.idle() }
    fn tend(&mut self) -> R<bool> { self.tend() }
    fn settle(&mut self) -> R<()> { self.settle() }
    fn pending(&self) -> usize { self.pending_bytes() }
    fn space(&mut self) -> Space { Space { bs: self.bs as u64, blocks: self.blocks as u64, free: self.free_blocks, inodes: self.inodes as u64, free_inodes: self.free_inodes as u64 } }
    fn describe(&self) -> String {
        alloc::format!("fs={}\nuuid={}\nlabel={}\nblock_size={}\nblocks={}\nfree_blocks={}\ninodes={}\nfree_inodes={}\njournal_blocks={}\n",
            self.kind(), self.uuid_string(), self.label, self.bs, self.blocks, self.free_blocks, self.inodes, self.free_inodes, self.journal_blocks())
    }
}
