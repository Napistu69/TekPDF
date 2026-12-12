//! Files passed on the command line: "TekPDF.exe C:\Docs\a.pdf b.pdf", a double-click on a
//! PDF in Explorer, or a second launch while TekPDF is already open.
use std::path::{Path, PathBuf};

use crate::files::ext;

pub fn is_openable(p: &Path) -> bool {
    !p.is_dir() && ext(p) == "pdf"
}

fn clean(arg: &str) -> Option<String> {
    let a = arg.trim().trim_matches('"');
    let a = a.strip_prefix("file:///").map(|r| if cfg!(windows) { r.to_string() } else { format!("/{r}") }).unwrap_or_else(|| a.to_string());
    (!a.is_empty()).then_some(a)
}

/// Every PDF named in `args` (args[0] is the program and is skipped; flags are ignored).
/// Relative paths are resolved against `cwd`. At most 32 files.
pub fn parse_open_args(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    args.iter().skip(1).filter(|a| !a.starts_with('-')).filter_map(|a| clean(a)).map(|a| {
        let p = PathBuf::from(&a);
        if p.is_absolute() { p } else { cwd.join(p) }
    }).filter(|p| is_openable(p)).take(32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn picks_pdfs_and_skips_flags() {
        let cwd = Path::new("/home/w");
        assert_eq!(parse_open_args(&s(&["tekpdf", "--diagnose", "notes.txt", "Report.PDF", "\"b.pdf\""]), cwd), vec![cwd.join("Report.PDF"), cwd.join("b.pdf")]);
        assert_eq!(parse_open_args(&s(&["tekpdf", "/abs/x.pdf"]), cwd), vec![PathBuf::from("/abs/x.pdf")]);
        assert!(parse_open_args(&s(&["tekpdf"]), cwd).is_empty());
        assert!(parse_open_args(&s(&["tekpdf", "evil.exe", "a.pdf.exe"]), cwd).is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn file_urls_are_accepted() {
        assert_eq!(parse_open_args(&s(&["tekpdf", "file:///tmp/a.pdf"]), Path::new("/")), vec![PathBuf::from("/tmp/a.pdf")]);
    }
}
