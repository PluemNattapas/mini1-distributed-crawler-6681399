use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Default)]
pub struct WebStats {
    // the total number of (unique) files found
    pub num_files: usize,
    // the total number of (unique) file extensions (.jpg is different from .jpeg)
    pub num_exts: usize,
    // the total number of files for each extension
    pub ext_counts: HashMap<String, usize>,
    // the total number of words in all HTML files combined, excluding
    // all HTML tags, attributes, and HTML comments
    pub total_word_count: u64,
}

impl WebStats {
    pub fn record_file(&mut self, ext: String) {
        self.num_files += 1;
        *self.ext_counts.entry(ext).or_insert(0) += 1;
        self.num_exts = self.ext_counts.len();
    }

    pub fn add_words(&mut self, n: u64) {
        self.total_word_count += n;
    }
}

impl fmt::Display for WebStats {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        writeln!(
            f,
            "files: {}   extensions: {}   words: {}",
            self.num_files, self.num_exts, self.total_word_count
        )?;

        let mut exts: Vec<_> = self.ext_counts.iter().collect();
        exts.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));

        write!(f, " ")?;
        for (ext, count) in exts {
            write!(f, "  {ext} {count}")?;
        }
        Ok(())
    }
}
