//! Đoán ngôn ngữ của sách để chọn gói OCR (mã Tesseract: `eng`, `vie`, `chi_sim`…), docs/DESIGN.md §6.2.
//! Hai nguồn: tên file ([`guess_from_name`]) và văn bản đã OCR của trang đầu ([`detect_text`]).

/// Danh sách ngôn ngữ BookUp cung cấp gói tải (thứ tự hiển thị): (mã Tesseract, tên tiếng Việt).
pub const LANGS: &[(&str, &str)] = &[
    ("eng", "Tiếng Anh"),
    ("vie", "Tiếng Việt"),
    ("chi_sim", "Tiếng Trung giản thể"),
    ("chi_tra", "Tiếng Trung phồn thể"),
    ("jpn", "Tiếng Nhật"),
    ("kor", "Tiếng Hàn"),
    ("fra", "Tiếng Pháp"),
    ("deu", "Tiếng Đức"),
    ("spa", "Tiếng Tây Ban Nha"),
    ("rus", "Tiếng Nga"),
    ("ita", "Tiếng Ý"),
    ("por", "Tiếng Bồ Đào Nha"),
    ("ara", "Tiếng Ả Rập"),
    ("hin", "Tiếng Hindi"),
    ("tha", "Tiếng Thái"),
    ("ukr", "Tiếng Ukraina"),
];

pub fn lang_name(code: &str) -> &str {
    LANGS.iter().find(|(c, _)| *c == code).map(|(_, n)| *n).unwrap_or(code)
}

#[derive(Default)]
struct Counts {
    letters: usize,
    han: usize,
    kana: usize,
    hangul: usize,
    cyrillic: usize,
    ukr: usize,
    arabic: usize,
    thai: usize,
    devanagari: usize,
    viet: usize,
    trad: usize,
    simp: usize,
}

const TRAD_ONLY: &str = "體國學們來電為這個說話與萬時開關車東書見長門問間風飛馬鳥魚麼點無愛電經義";
const SIMP_ONLY: &str = "体国学们来电为这个说话与万时开关车东书见长门问间风飞马鸟鱼么点无爱经义";

fn count(text: &str) -> Counts {
    let mut c = Counts::default();
    for ch in text.chars() {
        let u = ch as u32;
        let alpha = ch.is_alphabetic();
        if alpha {
            c.letters += 1;
        }
        match u {
            0x4E00..=0x9FFF | 0x3400..=0x4DBF => {
                c.han += 1;
                if TRAD_ONLY.contains(ch) {
                    c.trad += 1;
                }
                if SIMP_ONLY.contains(ch) {
                    c.simp += 1;
                }
            }
            0x3040..=0x30FF => c.kana += 1,
            0xAC00..=0xD7AF | 0x1100..=0x11FF => c.hangul += 1,
            0x0400..=0x04FF => {
                c.cyrillic += 1;
                if "іїєґІЇЄҐ".contains(ch) {
                    c.ukr += 1;
                }
            }
            0x0600..=0x06FF => c.arabic += 1,
            0x0E00..=0x0E7F => c.thai += 1,
            0x0900..=0x097F => c.devanagari += 1,
            // Chữ có dấu chỉ tiếng Việt dùng (dấu thanh trên nguyên âm mở rộng) + ă ơ ư đ; và dấu kết hợp (NFD).
            0x1EA0..=0x1EF9 | 0x0102 | 0x0103 | 0x01A0 | 0x01A1 | 0x01AF | 0x01B0 | 0x0110 | 0x0111 => c.viet += 1,
            0x0323 | 0x0309 | 0x031B => c.viet += 1,
            _ => {}
        }
    }
    c
}

/// Đoán ngôn ngữ từ tên file (và tiêu đề nếu có): chữ viết, dấu tiếng Việt, từ khóa như "tiếng Trung", "chinese".
pub fn guess_from_name(name: &str) -> Option<&'static str> {
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name);
    if let Some(l) = by_script(&count(stem), 1) {
        return Some(l);
    }
    let low = stem.to_lowercase().replace(['_', '-', '.'], " ");
    const KEYS: &[(&str, &[&str])] = &[
        ("vie", &["tiếng việt", "tieng viet", "vietnamese", "vietnam"]),
        ("chi_tra", &["phồn thể", "traditional chinese", "繁體"]),
        ("chi_sim", &["tiếng trung", "tieng trung", "trung quoc", "trung quốc", "chinese", "mandarin", "中文"]),
        ("jpn", &["tiếng nhật", "tieng nhat", "japanese", "nhật bản"]),
        ("kor", &["tiếng hàn", "tieng han", "korean", "hàn quốc"]),
        ("rus", &["tiếng nga", "tieng nga", "russian"]),
        ("fra", &["tiếng pháp", "tieng phap", "french", "français"]),
        ("deu", &["tiếng đức", "tieng duc", "german", "deutsch"]),
        ("spa", &["tiếng tây ban nha", "spanish", "español"]),
        ("ita", &["tiếng ý", "italian", "italiano"]),
        ("por", &["tiếng bồ đào nha", "portuguese", "português"]),
        ("eng", &["tiếng anh", "tieng anh", "english"]),
    ];
    KEYS.iter().find(|(_, ks)| ks.iter().any(|k| low.contains(k))).map(|(l, _)| *l)
}

/// `min`: số ký tự tối thiểu của chữ viết đó (tên file ngắn: 1 ký tự là đủ).
fn by_script(c: &Counts, min: usize) -> Option<&'static str> {
    if c.kana >= min && c.kana * 10 >= c.han {
        return Some("jpn");
    }
    if c.hangul >= min {
        return Some("kor");
    }
    if c.han >= min {
        return Some(if c.trad > c.simp { "chi_tra" } else { "chi_sim" });
    }
    if c.cyrillic >= min {
        return Some(if c.ukr > 0 { "ukr" } else { "rus" });
    }
    if c.arabic >= min {
        return Some("ara");
    }
    if c.thai >= min {
        return Some("tha");
    }
    if c.devanagari >= min {
        return Some("hin");
    }
    if c.viet >= min {
        return Some("vie");
    }
    None
}

const STOP: &[(&str, &[&str])] = &[
    ("eng", &["the", "and", "of", "to", "in", "that", "was", "it", "with", "for", "his", "her", "you", "said"]),
    ("fra", &["le", "la", "les", "des", "et", "est", "que", "une", "dans", "pour", "pas", "qui", "elle", "il"]),
    ("deu", &["der", "die", "und", "das", "ist", "nicht", "ein", "ich", "mit", "auf", "sie", "den", "zu", "von"]),
    ("spa", &["el", "la", "los", "las", "que", "de", "y", "en", "un", "una", "con", "por", "se", "su"]),
    ("ita", &["il", "di", "che", "la", "e", "un", "per", "non", "una", "con", "sono", "della", "del", "le"]),
    ("por", &["o", "os", "as", "de", "que", "e", "um", "uma", "para", "com", "não", "em", "se", "do"]),
];

/// Đoán ngôn ngữ từ văn bản OCR (chữ viết trước, rồi từ phổ biến cho chữ Latin). `None` nếu quá ít/không chắc.
pub fn detect_text(text: &str) -> Option<&'static str> {
    let c = count(text);
    if c.letters < 20 {
        return None;
    }
    let share = |n: usize| n * 100 >= c.letters * 25;
    if share(c.han) || share(c.kana + c.hangul) || share(c.cyrillic) || share(c.arabic) || share(c.thai) || share(c.devanagari) {
        let min = (c.letters / 8).max(3);
        return by_script(&c, min);
    }
    if c.viet * 100 >= c.letters {
        return Some("vie");
    }
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|ch: char| !ch.is_alphabetic()).filter(|w| !w.is_empty()).collect();
    let mut best: Option<(&'static str, usize)> = None;
    let mut second = 0;
    for (lang, list) in STOP {
        let score = words.iter().filter(|w| list.contains(w)).count();
        match best {
            Some((_, b)) if score <= b => second = second.max(score),
            _ => {
                if let Some((_, b)) = best {
                    second = second.max(b);
                }
                best = Some((lang, score));
            }
        }
    }
    best.filter(|(_, s)| *s >= 4 && *s > second + second / 3).map(|(l, _)| l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doan_tu_ten_file() {
        assert_eq!(guess_from_name("Truyện Kiều bản chú giải.pdf"), Some("vie"));
        assert_eq!(guess_from_name("Đại Nam thực lục.pdf"), Some("vie"));
        assert_eq!(guess_from_name("红楼梦.pdf"), Some("chi_sim"));
        assert_eq!(guess_from_name("源氏物語 ひらがな.pdf"), Some("jpn"));
        assert_eq!(guess_from_name("한국어 소설.pdf"), Some("kor"));
        assert_eq!(guess_from_name("Война и мир.pdf"), Some("rus"));
        assert_eq!(guess_from_name("book_chinese_vol1.pdf"), Some("chi_sim"));
        assert_eq!(guess_from_name("sach tieng Trung.pdf"), Some("chi_sim"));
        assert_eq!(guess_from_name("Alice_ban_scan.pdf"), None);
    }

    #[test]
    fn doan_tu_van_ban() {
        assert_eq!(
            detect_text(
                "Alice was beginning to get very tired of sitting by her sister on the bank, and of having nothing to do"
            ),
            Some("eng")
        );
        assert_eq!(
            detect_text("Le petit prince est une œuvre de langue française et il est publié dans le monde pour les enfants"),
            Some("fra")
        );
        assert_eq!(
            detect_text("Chị em Kiều đang ngồi trong vườn, trời đã về chiều, hoa đào rụng đầy lối nhỏ trước sân nhà"),
            Some("vie")
        );
        assert_eq!(
            detect_text("天下大势，分久必合，合久必分。周末七国分争，并入于秦。及秦灭之后，楚汉分争，又并入于汉。"),
            Some("chi_sim")
        );
        assert_eq!(
            detect_text("天下大勢，分久必合，合久必分。周末七國分爭，並入於秦。及秦滅之後，楚漢分爭，又並入於漢。這個時候"),
            Some("chi_tra")
        );
        assert_eq!(
            detect_text("吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。何でも薄暗いじめじめした所"),
            Some("jpn")
        );
        assert_eq!(detect_text("ngắn"), None);
    }
}
