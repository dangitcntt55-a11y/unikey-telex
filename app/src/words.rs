//! The file with the English words that the user has taught, see ukcore::learned.
//!
//! One word per line. It can be changed by hand: it is read again as soon as it is saved.
//! Without it, only the first words are known.

use std::path::{Path, PathBuf};
use std::time::SystemTime;
use ukcore::learned::{pack, unpack, Words, MAX_LEARNED};

const NAME: &str = "tu-tieng-anh.txt";
const HEADER: &str = "\u{FEFF}\
# TỪ TIẾNG ANH UNIKEY ĐÃ NHỚ\r\n\
#\r\n\
# Khi bạn gõ những từ này rồi bấm dấu cách, UniKey giữ nguyên chữ tiếng Anh.\r\n\
# Có sẵn những từ mà chữ Việt trùng với nó hiếm gặp. UniKey tự thêm một từ sau vài lần bạn gõ lặp phím dấu để bỏ dấu, ví dụ tesst để ra test.\r\n\
# Bạn cũng có thể tự thêm hoặc xoá: mỗi dòng một từ, từ 2 đến 12 chữ cái, tối đa 200 từ.\r\n\
# Lưu file là có hiệu lực ngay. File chỉ nằm trên máy này. Xoá file là về lại danh sách ban đầu.\r\n\
\r\n";

/// Known from the beginning, with the agreement of the user. Their Vietnamese twins (ứa, í, ò, ì,
/// tét...) are found less than 12 times in a million words. The others (cả, đi, thế, đã) are not
/// guessed.
const FIRST: &str = "air box bus cost gas has here hers his how if is most must nor now of room row see seen sir \
    tax taxi test tree turn us virus was";

fn parse(text: &str) -> Vec<u64> {
    let lines = text.trim_start_matches('\u{FEFF}').lines().filter(|l| !l.trim_start().starts_with('#'));
    let mut words: Vec<u64> = lines.flat_map(str::split_whitespace).filter_map(|w| pack(w.as_bytes())).collect();
    words.sort_unstable();
    words.dedup();
    words.truncate(MAX_LEARNED);
    words
}

#[derive(Default)]
pub struct WordFile {
    file: PathBuf,
    time: Option<SystemTime>,
    /// What the file contains
    known: Vec<u64>,
}

impl WordFile {
    /// The programs may still have the words of the last time: the file decides.
    pub fn new(folder: &Path, words: &Words) -> WordFile {
        let mut f = WordFile { file: folder.join(NAME), ..WordFile::default() };
        f.read(words);
        f
    }

    fn changed_at(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.file).and_then(|m| m.modified()).ok()
    }

    fn read(&mut self, words: &Words) {
        self.time = self.changed_at();
        match std::fs::read(&self.file) {
            Ok(data) => self.known = parse(&String::from_utf8_lossy(&data)),
            Err(_) if self.time.is_some() => {
                self.time = None; // in use: again next time
                return;
            }
            Err(_) => self.known = parse(FIRST),
        }
        words.replace(&self.known);
    }

    /// From time to time.
    pub fn update(&mut self, words: &Words) {
        if self.changed_at() != self.time {
            return self.read(words);
        }
        let learned = words.learned();
        if learned != self.known {
            self.known = learned;
            self.write();
        }
    }

    fn write(&mut self) {
        let mut lines: Vec<String> = self.known.iter().map(|&w| unpack(w) + "\r\n").collect();
        lines.sort();
        if let Some(folder) = self.file.parent() {
            let _ = std::fs::create_dir_all(folder);
        }
        let _ = std::fs::write(&self.file, HEADER.to_string() + &lines.concat());
        self.time = self.changed_at();
    }

    /// For the user, who wants to see it.
    pub fn path(&mut self) -> &Path {
        if !self.file.exists() {
            self.write();
        }
        &self.file
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// There were 103 before version 4.2.0, and 59 are left without the first words.
    #[test]
    fn common_english_words() {
        let words = Words::default();
        words.replace(&parse(FIRST));
        let typed = |w: &str| {
            let mut c = ukcore::composer::Composer::new(true);
            for k in w.bytes().chain([b' ']) {
                c.key(k, Some(&words));
            }
            String::from_utf16_lossy(c.text())
        };
        let all = include_str!("../../engine/src/common.txt").split_whitespace();
        let bad: Vec<_> = all.filter(|w| typed(w) != *w).collect();
        assert!(bad.len() <= 29, "{} {bad:?}", bad.len());
        for (keys, want) in [("car", "cả"), ("did", "đi"), ("thees", "thế"), ("tets", "tét"), ("nowj", "nợ")] {
            assert_eq!(typed(keys), want);
        }
    }

    #[test]
    fn the_file_and_the_memory() {
        let folder = std::env::temp_dir().join(format!("ukthu-tu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let words = Words::default();
        let pack = |w: &str| super::pack(w.as_bytes()).unwrap();
        words.replace(&[pack("old")]);
        let mut f = WordFile::new(&folder, &words);
        assert_eq!(words.learned(), parse(FIRST), "without a file");
        f.update(&words);
        assert!(!folder.exists(), "nothing is written before something is learned");

        words.replace(&[pack("test"), pack("car")]);
        f.update(&words);
        let text = std::fs::read_to_string(folder.join(NAME)).unwrap();
        assert!(text.starts_with(HEADER) && text.ends_with("\r\n\r\ncar\r\ntest\r\n"));

        // the user changes it
        let set = |text: &str, seconds: u64| {
            std::fs::write(folder.join(NAME), text).unwrap();
            let time = SystemTime::now() + std::time::Duration::from_secs(seconds);
            std::fs::File::options().write(true).open(folder.join(NAME)).unwrap().set_modified(time).unwrap();
        };
        set("\u{FEFF}# car\nTest bus\r\n  x tiếng thisistoolongforit", 10);
        f.update(&words);
        assert_eq!(words.learned(), { let mut l = [pack("test"), pack("bus")]; l.sort(); l });
        assert_eq!(WordFile::new(&folder, &words).known, words.learned());

        std::fs::remove_file(folder.join(NAME)).unwrap();
        f.update(&words);
        assert_eq!(words.learned(), parse(FIRST));
        assert!(std::fs::read_to_string(f.path()).unwrap().contains("\r\ntest\r\n"));
        set("\u{FEFF}# nothing", 20);
        f.update(&words);
        assert!(words.learned().is_empty(), "an empty file");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
