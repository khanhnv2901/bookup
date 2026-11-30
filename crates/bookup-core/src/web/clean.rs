//! Làm sạch danh sách đoạn lấy từ trang web: bỏ dòng quảng cáo / watermark / điều hướng,
//! bỏ đoạn lặp, chuẩn hoá khoảng trắng.

use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static JUNK: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        // Truyện chữ tiếng Việt
        r"(?i)^(các )?(bạn|quý vị)?\s*đang đọc (truyện|chương|bài)?.{0,60}(tại|trên|ở)\b",
        r"(?i)^đọc truyện (online |miễn phí |hay )?(tại|trên)\b",
        r"(?i)^nguồn\s*[:：]",
        r"(?i)^(\W*)(chương|chuong)\s+(trước|sau|tiếp|kế|trước đó|tiếp theo)(\W*(chương|chuong)\s+(trước|sau|tiếp|kế|tiếp theo))?\W*$",
        r"(?i)^(\W*)(trang|chap)\s+(trước|sau)\W*$",
        r"(?i)báo lỗi chương",
        r"(?i)^báo lỗi\b",
        r"(?i)theo dõi.{0,50}(facebook|fanpage|youtube|zalo|telegram|tiktok)",
        r"(?i)^(like|share|chia sẻ)( và| &)?( share| chia sẻ)?\W*$",
        r"(?i)^(truyện|chương) được (đăng|cập nhật|dịch) (tại|bởi|trên)\b",
        // Tiếng Anh
        r"(?i)^\W*(next|previous|prev)\s+chapter\W*$",
        r"(?i)^\W*(next|previous|prev)\W*$",
        r"(?i)^\W*advertisement\W*$",
        r"(?i)^quảng cáo\b.{0,60}$",
        r"(?i)^(tin|bài) (liên quan|đọc nhiều|cùng chuyên mục)\b.{0,60}$",
        r"(?i)^\W*(share|tweet|pin it)( this)?\W*$",
        r"(?i)^\W*(continue reading|read more|related articles?|related posts?)\W*$",
        r"(?i)\b(stolen|taken) (from|without).{0,60}(royal ?road|the author|permission)",
        r"(?i)^support the author\b",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("regex"))
    .collect()
});

/// True nếu đoạn là dòng rác (quảng cáo, điều hướng…). Chỉ xét đoạn ngắn: đoạn văn dài thật không bị loại.
pub fn is_junk(p: &str) -> bool {
    if p.chars().count() > 160 {
        return false;
    }
    JUNK.iter().any(|r| r.is_match(p))
}

fn norm_key(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Làm sạch. `skip_titles`: các tiêu đề (tên bài / tên chương) — đoạn đầu trùng với chúng sẽ bị bỏ vì UI đã hiển thị riêng.
pub fn clean_paragraphs(paras: Vec<String>, skip_titles: &[&str], author: Option<&str>) -> Vec<String> {
    let author_key = author.map(norm_key).filter(|a| a.chars().count() >= 3);
    let titles: Vec<String> = skip_titles.iter().map(|t| norm_key(t)).filter(|t| !t.is_empty()).collect();
    let mut out: Vec<String> = Vec::with_capacity(paras.len());
    let mut seen: HashSet<String> = HashSet::new();
    for p in paras {
        let p = crate::text::clean(&p.replace(['\n', '\r'], " "));
        if p.is_empty() || !p.chars().any(|c| c.is_alphanumeric()) && p.chars().count() > 12 {
            continue;
        }
        if is_junk(&p) {
            continue;
        }
        let key = norm_key(&p);
        if out.len() < 3 && titles.contains(&key) {
            continue;
        }
        if let Some(a) = &author_key {
            // Dòng chỉ có tên tác giả, hoặc dòng ký tên/ngày tháng ngắn đầu bài ("Nguyễn Văn A · 01/11/2026").
            let short_byline = out.len() < 2 && p.chars().count() <= a.chars().count() + 30 && key.contains(a.as_str());
            if key == *a || short_byline {
                continue;
            }
        }
        // Lặp liền kề (mọi độ dài) hoặc lặp xa với đoạn dài.
        if out.last().is_some_and(|l| norm_key(l) == key) {
            continue;
        }
        if p.chars().count() >= 40 && !seen.insert(key) {
            continue;
        }
        out.push(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_watermarks_and_nav() {
        let input = vec![
            "Bạn đang đọc truyện Thử Nghiệm tại website truyenabc.vn".to_string(),
            "Gió thổi qua mái nhà cũ, mang theo mùi mưa đầu mùa.".to_string(),
            "Nguồn: truyenabc.vn".to_string(),
            "Chương trước Chương sau".to_string(),
            "Báo lỗi chương".to_string(),
            "Theo dõi chúng tôi trên Facebook để nhận chương mới".to_string(),
            "Next Chapter".to_string(),
            "Nàng quay lại nhìn, nhưng không còn ai ở đó.".to_string(),
        ];
        let out = clean_paragraphs(input, &[], None);
        assert_eq!(
            out,
            vec!["Gió thổi qua mái nhà cũ, mang theo mùi mưa đầu mùa.", "Nàng quay lại nhìn, nhưng không còn ai ở đó."]
        );
    }

    #[test]
    fn dedupes_and_drops_leading_title() {
        let long = "Đây là một đoạn khá dài được lặp lại hai lần trong cùng một trang web.".to_string();
        let out = clean_paragraphs(
            vec!["Chương 1: Khởi đầu".into(), "***".into(), "***".into(), long.clone(), "Xen kẽ.".into(), long],
            &["Chương 1: Khởi đầu"],
            None,
        );
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!(out[0], "***");
    }

    #[test]
    fn removes_ad_lines() {
        assert!(is_junk("Quảng cáo: mua ngay để được giảm giá"));
        assert!(is_junk("Advertisement"));
        assert!(!is_junk("Quảng cáo là một ngành mà người ta nói nhiều nhưng ít người hiểu rõ, và câu chuyện này kể về nó trong suốt nhiều năm trời dài dằng dặc."));
    }

    #[test]
    fn keeps_long_paragraphs_that_mention_keywords() {
        let p = "Anh ta nói rằng nguồn: một người bạn cũ đã kể lại câu chuyện này cho anh vào một đêm mưa gió, và từ đó anh không bao giờ quên. Đó là lý do anh trở về.";
        assert_eq!(clean_paragraphs(vec![p.into()], &[], None).len(), 1);
    }
}
