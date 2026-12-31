//! Paths as the frontend sees them: always `/`, and never the `\\?\` form that
//! `canonicalize` returns on Windows. Counterpart of `frontend/src/lib/utils/paths.ts`.

use std::path::Path;

/// A path to hand to the frontend. It comes back as is; `std::fs` accepts `/` on Windows.
pub fn to_app_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    // Elsewhere a backslash is a legal character in a file name.
    if cfg!(windows) {
        from_windows(&text)
    } else {
        text.into_owned()
    }
}

fn from_windows(text: &str) -> String {
    let plain = match (text.strip_prefix(r"\\?\UNC\"), text.strip_prefix(r"\\?\")) {
        (Some(share), _) => format!(r"\\{share}"),
        (None, Some(rest)) => rest.to_string(),
        (None, None) => text.to_string(),
    };
    plain.replace('\\', "/")
}

/// A path or URL for `explorer.exe`, which does not understand `/` or `\\?\` in paths.
#[cfg(windows)]
pub fn for_explorer(path: &Path) -> String {
    let text = to_app_path(path);
    if text.contains("://") || text.starts_with("mailto:") {
        path.to_string_lossy().into_owned()
    } else {
        text.replace('/', "\\")
    }
}

/// The path in a `file://` URL, without the scheme and already decoded.
pub fn from_file_url(rest: &str) -> String {
    if !cfg!(windows) {
        return rest.to_string();
    }
    match rest.strip_prefix('/') {
        // file:///C:/a.md
        Some(path) if path.as_bytes().get(1) == Some(&b':') => path.to_string(),
        Some(_) => rest.to_string(),
        // file://server/share/a.md
        None => format!("//{rest}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_become_app_paths() {
        assert_eq!(from_windows(r"C:\Notes\a b.md"), "C:/Notes/a b.md");
        assert_eq!(from_windows(r"\\?\C:\Notes\a.md"), "C:/Notes/a.md");
        assert_eq!(from_windows(r"\\server\share\a.md"), "//server/share/a.md");
        assert_eq!(
            from_windows(r"\\?\UNC\server\share\a.md"),
            "//server/share/a.md"
        );
        assert_eq!(from_windows(r".\a.md"), "./a.md");
    }

    #[cfg(windows)]
    #[test]
    fn explorer_gets_backslashes_and_urls_stay_whole() {
        let explorer = |p: &str| for_explorer(Path::new(p));
        assert_eq!(explorer("C:/Notes/a.md"), r"C:\Notes\a.md");
        assert_eq!(explorer(r"\\?\C:\Notes\a.md"), r"C:\Notes\a.md");
        assert_eq!(explorer("//server/share/a.md"), r"\\server\share\a.md");
        assert_eq!(explorer("https://example.com/a"), "https://example.com/a");
        assert_eq!(explorer("mailto:a@example.com"), "mailto:a@example.com");
    }

    #[cfg(windows)]
    #[test]
    fn file_urls_and_shares_are_absolute() {
        assert_eq!(from_file_url("/C:/Notes/a.md"), "C:/Notes/a.md");
        assert_eq!(from_file_url("server/share/a.md"), "//server/share/a.md");
        assert!(Path::new("//server/share/a.md").is_absolute());
        assert!(Path::new("C:/a.md").is_absolute());
    }
}
