//! In-memory filename search. The provider has no UI or platform dependencies.
mod matcher;
mod walker;

pub use matcher::{FileMatcher, match_files};
pub use walker::{FileIndex, probe_files};

#[derive(PartialEq, Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    #[cfg(test)]
    pub name_lower: String,
    pub rel_path: String,
    #[cfg(test)]
    pub rel_path_lower: String,
    pub parent_rel: String,
    pub abs_path: String,
    pub is_dir: bool,
    pub is_text: bool,
    pub ext: String,
    pub ext_lower: String,
    pub depth: u16,
}

impl FileEntry {
    pub fn new(
        name: String,
        rel_path: String,
        parent_rel: String,
        abs_path: String,
        is_dir: bool,
        is_text: bool,
        ext: String,
    ) -> Self {
        #[cfg(test)]
        let name_lower = name.to_lowercase();
        #[cfg(test)]
        let rel_path_lower = rel_path.to_lowercase();
        let ext_lower = ext.to_ascii_lowercase();
        let depth = rel_path
            .bytes()
            .filter(|&b| b == b'/')
            .count()
            .min(u16::MAX as usize) as u16;
        Self {
            name,
            #[cfg(test)]
            name_lower,
            rel_path,
            #[cfg(test)]
            rel_path_lower,
            parent_rel,
            abs_path,
            is_dir,
            is_text,
            ext,
            ext_lower,
            depth,
        }
    }
}
