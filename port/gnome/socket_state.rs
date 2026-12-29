//! Inspect the exact path in Linux's kernel Unix socket table. Any live entry
//! is conservatively considered occupied; only the extension may recover.
pub fn listed(table: &[u8], path: &[u8]) -> bool {
    if path.is_empty() {
        return false;
    }
    table.split(|b| *b == b'\n').any(|mut line| {
        for _ in 0..7 {
            line = &line[line
                .iter()
                .position(|b| !b.is_ascii_whitespace())
                .unwrap_or(line.len())..];
            let Some(end) = line.iter().position(u8::is_ascii_whitespace) else {
                return false;
            };
            line = &line[end..];
        }
        line = &line[line
            .iter()
            .position(|b| !b.is_ascii_whitespace())
            .unwrap_or(line.len())..];
        line == path
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_path_and_stale_file() {
        let t=b"Num RefCount Protocol Flags Type St Inode Path\n000: 00000002 00000000 00010000 0001 01 123 /run/user/1000/voideye-gnome-v4.sock\n001: 00000002 00000000 00000000 0001 03 456 /run/user/1000/space name\n002: 00000002 00000000 00000000 0001 03 567\n";
        assert!(listed(t, b"/run/user/1000/voideye-gnome-v4.sock"));
        assert!(listed(t, b"/run/user/1000/space name"));
        assert!(!listed(t, b"/run/user/1000/voideye-gnome-v3.sock"));
        assert!(!listed(t, b"/run/user/1000/voideye-gnome-v4.sock-extra"));
        assert!(!listed(t, b""));
    }
}
