//! Xuất sách ra file: định dạng thường (TXT/MD/HTML/EPUB) và định dạng "ngụy trang"
//! trông như tài liệu công việc (Excel, CSV cho Google Sheets, mã nguồn, log, email...).

mod azw3;
mod disguise;
mod docx;
mod plain;

use crate::model::{resolve_content, Book, ContentMode, Translation};
use anyhow::{bail, Result};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize)]
pub struct FormatInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub ext: &'static str,
    /// "normal" | "disguise"
    pub group: &'static str,
    pub description: &'static str,
}

pub fn formats() -> Vec<FormatInfo> {
    vec![
        FormatInfo {
            id: "txt", label: "Văn bản (.txt)", ext: "txt", group: "normal", description: "Bản mềm thuần chữ"
        },
        FormatInfo {
            id: "md",
            label: "Markdown (.md)",
            ext: "md",
            group: "normal",
            description: "Có tiêu đề chương, mở được trong mọi editor",
        },
        FormatInfo {
            id: "html",
            label: "Trang web (.html)",
            ext: "html",
            group: "normal",
            description: "Mở bằng trình duyệt, có mục lục",
        },
        FormatInfo {
            id: "epub",
            label: "Ebook (.epub)",
            ext: "epub",
            group: "normal",
            description: "Đọc trên Kindle (qua Send to Kindle), Kobo, điện thoại",
        },
        FormatInfo {
            id: "azw3",
            label: "Kindle (.azw3)",
            ext: "azw3",
            group: "normal",
            description: "Chép thẳng vào Kindle qua cáp USB (thư mục documents)",
        },
        FormatInfo {
            id: "docx",
            label: "Word (.docx)",
            ext: "docx",
            group: "normal",
            description: "Mở và sửa bằng Word, LibreOffice, Google Docs",
        },
        FormatInfo {
            id: "xlsx",
            label: "Bảng tính Excel (.xlsx)",
            ext: "xlsx",
            group: "disguise",
            description: "Báo cáo chi phí giả; nội dung nằm ở cột Ghi chú",
        },
        FormatInfo {
            id: "csv",
            label: "CSV cho Google Sheets (.csv)",
            ext: "csv",
            group: "disguise",
            description: "Import vào Google Sheets: File > Import",
        },
        FormatInfo {
            id: "py",
            label: "Mã Python (.py)",
            ext: "py",
            group: "disguise",
            description: "Nội dung nằm trong docstring, mở bằng VS Code",
        },
        FormatInfo {
            id: "ts",
            label: "Mã TypeScript (.ts)",
            ext: "ts",
            group: "disguise",
            description: "Nội dung nằm trong JSDoc",
        },
        FormatInfo {
            id: "java",
            label: "Mã Java (.java)",
            ext: "java",
            group: "disguise",
            description: "Nội dung nằm trong Javadoc",
        },
        FormatInfo {
            id: "sql",
            label: "Script SQL (.sql)",
            ext: "sql",
            group: "disguise",
            description: "Migration database với chú thích dài",
        },
        FormatInfo {
            id: "log",
            label: "Log hệ thống (.log)",
            ext: "log",
            group: "disguise",
            description: "Mỗi câu là một dòng log, trông như đang debug",
        },
        FormatInfo {
            id: "json",
            label: "Cấu hình JSON (.json)",
            ext: "json",
            group: "disguise",
            description: "File config với trường description",
        },
        FormatInfo {
            id: "eml",
            label: "Email (.eml)",
            ext: "eml",
            group: "disguise",
            description: "Mở bằng Outlook / Thunderbird như một email công việc",
        },
        FormatInfo {
            id: "minutes",
            label: "Biên bản họp (.md)",
            ext: "md",
            group: "disguise",
            description: "Trông như biên bản cuộc họp dài",
        },
    ]
}

pub fn format_info(id: &str) -> Option<FormatInfo> {
    formats().into_iter().find(|f| f.id == id)
}

/// Ngôn ngữ (BCP 47) ghi vào `lang` của bản xuất: gốc / song ngữ → ngôn ngữ sách ("und" nếu chưa rõ); dịch → ngôn ngữ bản dịch.
pub fn content_lang(book: &Book, translation: Option<&Translation>, mode: ContentMode) -> String {
    match (mode, translation) {
        (ContentMode::Translated, Some(t)) if !t.lang.trim().is_empty() => t.lang.clone(),
        _ => book.detect_language().unwrap_or_else(|| "und".into()),
    }
}

pub fn export(book: &Book, translation: Option<&Translation>, mode: ContentMode, format: &str, out: &Path) -> Result<()> {
    export_with_cover(book, translation, mode, format, out, None)
}

/// Như `export`, kèm ảnh bìa JPEG (hiện chỉ AZW3 dùng: Kindle hiện bìa trong thư viện).
pub fn export_with_cover(
    book: &Book,
    translation: Option<&Translation>,
    mode: ContentMode,
    format: &str,
    out: &Path,
    cover: Option<&[u8]>,
) -> Result<()> {
    if mode != ContentMode::Original && translation.is_none_or(|t| t.translated_count() == 0) {
        bail!("Sách chưa được dịch. Hãy dịch trước hoặc chọn xuất bản gốc.");
    }
    let chapters = resolve_content(book, translation, mode);
    let lang = content_lang(book, translation, mode);
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match format {
        "txt" => plain::txt(book, &chapters, out),
        "md" => plain::markdown(book, &chapters, &lang, out),
        "html" => plain::html(book, &chapters, &lang, out),
        "epub" => plain::epub(book, &chapters, &lang, out),
        "azw3" => azw3::azw3(book, &chapters, &lang, cover, out),
        "docx" => docx::docx(book, &chapters, &lang, out),
        "xlsx" => disguise::xlsx(book, &chapters, out),
        "csv" => disguise::csv(book, &chapters, out),
        "py" => disguise::code(book, &chapters, disguise::Lang::Python, out),
        "ts" => disguise::code(book, &chapters, disguise::Lang::TypeScript, out),
        "java" => disguise::code(book, &chapters, disguise::Lang::Java, out),
        "sql" => disguise::code(book, &chapters, disguise::Lang::Sql, out),
        "log" => disguise::log(book, &chapters, out),
        "json" => disguise::json(book, &chapters, out),
        "eml" => disguise::eml(book, &chapters, out),
        "minutes" => disguise::minutes(book, &chapters, out),
        other => bail!("định dạng xuất không hỗ trợ: {other}"),
    }
}

/// Định dạng dùng được khi chuyển hàng loạt (bản mềm; ngụy trang có tên file cố định nên không hợp).
pub fn batch_formats() -> Vec<FormatInfo> {
    formats().into_iter().filter(|f| f.group == "normal").collect()
}

/// Tên file khi chuyển hàng loạt: tên gợi ý + hậu tố nội dung (bản dịch `-en`, song ngữ `-song-ngu`)
/// để xuất cả bản gốc lẫn bản dịch vào cùng thư mục không đè nhau.
pub fn batch_file_name(book: &Book, format: &str, mode: ContentMode, lang: &str) -> String {
    let name = suggested_file_name(book, format);
    let (stem, ext) = name.rsplit_once('.').unwrap_or((&name, "txt"));
    let suffix = match mode {
        ContentMode::Original => String::new(),
        ContentMode::Translated => format!("-{}", crate::text::slugify(lang)),
        ContentMode::Bilingual => "-song-ngu".into(),
    };
    format!("{stem}{suffix}.{ext}")
}

/// Đường dẫn chưa có file: `ten.epub` → `ten (2).epub` → `ten (3).epub`…
pub fn unique_path(dir: &Path, name: &str) -> std::path::PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s, format!(".{e}")),
        None => (name, String::new()),
    };
    (2..).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| !p.exists()).expect("luôn tìm được tên trống")
}

/// Tên file gợi ý cho từng định dạng (định dạng ngụy trang dùng tên "công việc").
pub fn suggested_file_name(book: &Book, format: &str) -> String {
    let slug = crate::text::slugify(&book.title);
    match format {
        "xlsx" => "Bao_cao_chi_phi_Q4.xlsx".into(),
        "csv" => "data_export_q4.csv".into(),
        "py" => "data_pipeline.py".into(),
        "ts" => "orderService.ts".into(),
        "java" => "LedgerReconciliationService.java".into(),
        "sql" => "V42__migrate_ledger.sql".into(),
        "log" => "app-server.log".into(),
        "json" => "service.config.json".into(),
        "eml" => "RE_Cap_nhat_tien_do_du_an.eml".into(),
        "minutes" => "Bien_ban_hop_dieu_phoi.md".into(),
        f => format!("{slug}.{}", format_info(f).map(|i| i.ext).unwrap_or("txt")),
    }
}
