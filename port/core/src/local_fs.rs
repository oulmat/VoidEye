//! Only regular files are read as preferences or shader source. Never block
//! on a FIFO accidentally left at a config or pack path.
use std::{
    fs::{self, File, OpenOptions},
    io,
    path::Path,
};
pub(crate) fn open_regular(path: &Path) -> io::Result<File> {
    let bad = || io::Error::new(io::ErrorKind::InvalidInput, "not a regular local file");
    let before = fs::symlink_metadata(path)?;
    if !before.is_file() || before.file_type().is_symlink() {
        return Err(bad());
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        if before.file_attributes() & 0x400 != 0 {
            return Err(bad());
        }
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Kept dependency-free for the offline crate. Definitions verified
        // against Linux UAPI asm-generic/fcntl.h and arm64's asm/fcntl.h;
        // Darwin uses xnu/bsd/sys/fcntl.h. O_NOFOLLOW differs on AArch64!
        #[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "x86")))]
        options.custom_flags((1 << 17) | (1 << 11));
        #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "arm")))]
        options.custom_flags((1 << 15) | (1 << 11));
        #[cfg(target_os = "macos")]
        options.custom_flags(0x0100 | 0x0004);
        #[cfg(not(any(
            target_os = "macos",
            all(
                target_os = "linux",
                any(
                    target_arch = "x86_64",
                    target_arch = "x86",
                    target_arch = "arm",
                    target_arch = "aarch64"
                )
            )
        )))]
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unsupported Unix open flags",
        ));
    }
    let f = options.open(path)?;
    let opened = f.metadata()?;
    if !opened.is_file() {
        return Err(bad());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if before.dev() != opened.dev() || before.ino() != opened.ino() {
            return Err(bad());
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if opened.file_attributes() & 0x400 != 0 {
            return Err(bad());
        }
    }
    Ok(f)
}
