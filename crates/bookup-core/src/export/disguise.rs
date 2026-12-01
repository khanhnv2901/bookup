//! Định dạng xuất "ngụy trang": nội dung sách nằm trong file trông như tài liệu công việc.
//!
//! Mọi dữ liệu giả sinh bằng RNG xác định (xorshift, seed = hash `book.id` + tên định dạng)
//! nên xuất lại cho ra đúng cùng một file.

use crate::model::{Book, ResolvedChapter};
use crate::text::{chunk_text, split_sentences, wrap};
use anyhow::{bail, Result};
use base64::Engine as _;
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Weekday};
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Python,
    TypeScript,
    Java,
    Sql,
}

// ───────────────────────── RNG xác định ─────────────────────────

pub(crate) struct Rng(u64);

impl Rng {
    pub fn new(book_id: &str, salt: &str) -> Self {
        let h = Sha256::digest(format!("{book_id}|{salt}").as_bytes());
        let mut b = [0u8; 8];
        b.copy_from_slice(&h[..8]);
        let s = u64::from_le_bytes(b);
        Rng(if s == 0 { 0x9E37_79B9_7F4A_7C15 } else { s })
    }
    pub fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Số nguyên trong [lo, hi].
    pub fn range(&mut self, lo: u64, hi: u64) -> u64 {
        lo + self.next() % (hi - lo + 1)
    }
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next() % items.len() as u64) as usize]
    }
    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }
}

fn write_text(out: &Path, s: &str) -> Result<()> {
    std::fs::write(out, s)?;
    Ok(())
}

/// Gom các câu liên tiếp thành cụm ≤ `max` ký tự (không cắt giữa từ).
fn clusters(paragraphs: &[String], max: usize) -> Vec<String> {
    let mut out = Vec::new();
    for p in paragraphs {
        let mut cur = String::new();
        for s in split_sentences(p) {
            for piece in chunk_text(&s, max) {
                let n = cur.chars().count();
                if !cur.is_empty() && n + 1 + piece.chars().count() > max {
                    out.push(std::mem::take(&mut cur));
                }
                if !cur.is_empty() {
                    cur.push(' ');
                }
                cur.push_str(&piece);
            }
        }
        if !cur.is_empty() {
            out.push(cur);
        }
    }
    out
}

fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ───────────────────────── XLSX / CSV ─────────────────────────

const DEPTS: [&str; 5] = ["Kế toán", "Kinh doanh", "IT", "Hành chính", "Marketing"];
const STATUSES: [&str; 3] = ["Đã duyệt", "Chờ duyệt", "Đang xử lý"];
const HEADERS: [&str; 7] = ["STT", "Ngày", "Mã hạng mục", "Bộ phận", "Trạng thái", "Số tiền (VNĐ)", "Ghi chú"];
const MAX_XLSX_ROWS: usize = 1_000_000;

struct Row {
    stt: usize,
    date: NaiveDate,
    code: String,
    dept: &'static str,
    status: &'static str,
    amount: u64,
    note: String,
    group: bool,
}

fn next_workday(mut d: NaiveDate) -> NaiveDate {
    d += Duration::days(1);
    while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
        d += Duration::days(1);
    }
    d
}

fn build_rows(book: &Book, chapters: &[ResolvedChapter]) -> Vec<Row> {
    let mut rng = Rng::new(&book.id, "sheet");
    let mut date = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
    let mut rows: Vec<Row> = Vec::new();
    let mut code_no = 0usize;
    for c in chapters {
        rows.push(Row {
            stt: rows.len() + 1,
            date,
            code: String::new(),
            dept: "",
            status: "Nhóm",
            amount: 0,
            note: format!("— {} —", one_line(&c.title)),
            group: true,
        });
        for cl in clusters(&c.paragraphs, 220) {
            if rng.chance(17) {
                date = next_workday(date);
            }
            code_no += 1;
            rows.push(Row {
                stt: rows.len() + 1,
                date,
                code: format!("CP-2026-{code_no:04}"),
                dept: DEPTS[rng.range(0, 4) as usize],
                status: rng.pick(&STATUSES),
                amount: rng.range(50, 50_000) * 1000,
                note: cl,
                group: false,
            });
        }
    }
    rows
}

pub fn xlsx(book: &Book, chapters: &[ResolvedChapter], out: &Path) -> Result<()> {
    use rust_xlsxwriter::{Color, ExcelDateTime, Format, FormatAlign, Formula, Workbook};
    let rows = build_rows(book, chapters);
    if rows.len() + 1 > MAX_XLSX_ROWS {
        bail!("Sách quá dài cho một bảng Excel ({} dòng). Hãy xuất CSV hoặc định dạng khác.", rows.len());
    }
    let mut wb = Workbook::new();
    let head = Format::new()
        .set_bold()
        .set_font_color(Color::White)
        .set_background_color(Color::RGB(0x1F3864))
        .set_align(FormatAlign::Center);
    let date_f = Format::new().set_num_format("dd/mm/yyyy");
    let money = Format::new().set_num_format("#,##0");
    let bold = Format::new().set_bold();
    let bold_money = Format::new().set_bold().set_num_format("#,##0");

    {
        let ws = wb.add_worksheet();
        ws.set_name("Data")?;
        for (c, h) in HEADERS.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, *h, &head)?;
        }
        for (i, r) in rows.iter().enumerate() {
            let row = (i + 1) as u32;
            ws.write_number(row, 0, r.stt as f64)?;
            let dt = ExcelDateTime::from_ymd(r.date.year() as u16, r.date.month() as u8, r.date.day() as u8)?;
            ws.write_datetime_with_format(row, 1, &dt, &date_f)?;
            if r.group {
                ws.write_string_with_format(row, 4, r.status, &bold)?;
                ws.write_string_with_format(row, 6, &r.note, &bold)?;
            } else {
                ws.write_string(row, 2, &r.code)?;
                ws.write_string(row, 3, r.dept)?;
                ws.write_string(row, 4, r.status)?;
                ws.write_number_with_format(row, 5, r.amount as f64, &money)?;
                ws.write_string(row, 6, &r.note)?;
            }
        }
        ws.set_freeze_panes(1, 0)?;
        ws.autofilter(0, 0, rows.len() as u32, 6)?;
        for (c, w) in [6.0, 12.0, 16.0, 14.0, 14.0, 16.0, 120.0].iter().enumerate() {
            ws.set_column_width(c as u16, *w)?;
        }
    }
    {
        let ws = wb.add_worksheet();
        ws.set_name("Tổng hợp")?;
        ws.write_string_with_format(0, 0, "Bộ phận", &head)?;
        ws.write_string_with_format(0, 1, "Tổng chi phí (VNĐ)", &head)?;
        ws.write_string_with_format(0, 2, "Số khoản", &head)?;
        let last = rows.len() + 1;
        for (i, d) in DEPTS.iter().enumerate() {
            let r = (i + 1) as u32;
            let sum: u64 = rows.iter().filter(|x| x.dept == *d).map(|x| x.amount).sum();
            let cnt = rows.iter().filter(|x| x.dept == *d).count();
            ws.write_string(r, 0, *d)?;
            let f =
                Formula::new(format!("=SUMIF(Data!$D$2:$D${last},A{},Data!$F$2:$F${last})", r + 1)).set_result(sum.to_string());
            ws.write_formula_with_format(r, 1, f, &money)?;
            let f = Formula::new(format!("=COUNTIF(Data!$D$2:$D${last},A{})", r + 1)).set_result(cnt.to_string());
            ws.write_formula(r, 2, f)?;
        }
        let total: u64 = rows.iter().map(|x| x.amount).sum();
        ws.write_string_with_format(6, 0, "Tổng cộng", &bold)?;
        let f = Formula::new("=SUM(B2:B6)").set_result(total.to_string());
        ws.write_formula_with_format(6, 1, f, &bold_money)?;
        let f = Formula::new("=SUM(C2:C6)").set_result(rows.iter().filter(|x| !x.group).count().to_string());
        ws.write_formula_with_format(6, 2, f, &bold)?;
        ws.set_column_width(0, 18.0)?;
        ws.set_column_width(1, 22.0)?;
        ws.set_column_width(2, 12.0)?;
    }
    wb.save(out)?;
    Ok(())
}

/// Ô CSV an toàn cho bảng tính: ô bắt đầu bằng `=`, `+`, `-`, `@`, tab hoặc CR sẽ bị Excel/Sheets hiểu là công thức
/// (CSV formula injection), nên thêm `'` phía trước để thành chữ thường.
fn csv_field(s: &str) -> String {
    let guarded;
    let s = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        guarded = format!("'{s}");
        guarded.as_str()
    } else {
        s
    };
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn csv(book: &Book, chapters: &[ResolvedChapter], out: &Path) -> Result<()> {
    let mut s = String::from('\u{FEFF}');
    s.push_str(&HEADERS.iter().map(|h| csv_field(h)).collect::<Vec<_>>().join(","));
    s.push_str("\r\n");
    for r in build_rows(book, chapters) {
        let amount = if r.group { String::new() } else { r.amount.to_string() };
        let cols = [
            r.stt.to_string(),
            r.date.format("%Y-%m-%d").to_string(),
            r.code.clone(),
            r.dept.to_string(),
            r.status.to_string(),
            amount,
            r.note.clone(),
        ];
        s.push_str(&cols.iter().map(|c| csv_field(c)).collect::<Vec<_>>().join(","));
        s.push_str("\r\n");
    }
    std::fs::write(out, s)?;
    Ok(())
}

// ───────────────────────── Mã nguồn / SQL ─────────────────────────

const NOUNS: [&str; 8] = ["ledger", "invoice", "batch", "record", "payment", "order", "account", "report"];

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

/// Dòng tài liệu (đã wrap) cho một nhóm đoạn; giữa các đoạn có dòng trống.
fn doc_lines(paras: &[String], width: usize, clean: &dyn Fn(&str) -> String) -> Vec<String> {
    let mut v = Vec::new();
    for (i, p) in paras.iter().enumerate() {
        if i > 0 {
            v.push(String::new());
        }
        v.extend(wrap(&clean(p), width));
    }
    v
}

fn push_prefixed(s: &mut String, lines: &[String], prefix: &str) {
    for l in lines {
        if l.is_empty() {
            s.push_str(prefix.trim_end());
        } else {
            s.push_str(prefix);
            s.push_str(l);
        }
        s.push('\n');
    }
}

pub fn code(book: &Book, chapters: &[ResolvedChapter], lang: Lang, out: &Path) -> Result<()> {
    let mut rng = Rng::new(&book.id, &format!("{lang:?}"));
    let mut s = String::new();
    let clean_py = |t: &str| t.replace("\"\"\"", "'''");
    let clean_c = |t: &str| t.replace("*/", "* /").replace("\\u", "\\ u");
    let clean_sql = |t: &str| one_line(t);

    match lang {
        Lang::Python => s.push_str(
            "\"\"\"Quarterly ledger reconciliation pipeline.\n\nLoads exported ledger entries, normalises amounts and publishes the\nreconciled batches to the reporting warehouse.\n\"\"\"\nfrom __future__ import annotations\n\nimport logging\n\nlogger = logging.getLogger(__name__)\n\n",
        ),
        Lang::TypeScript => s.push_str(
            "/**\n * Order service handlers.\n * Generated for the quarterly reconciliation workflow.\n */\nimport type { Request, Response } from \"./http\";\n\n",
        ),
        Lang::Java => s.push_str(
            "package vn.company.ledger;\n\nimport java.util.ArrayList;\nimport java.util.List;\n\n/**\n * Ledger reconciliation service.\n */\npublic class LedgerReconciliationService {\n\n    public static class Record {\n        private double amount;\n\n        public double getAmount() {\n            return amount;\n        }\n    }\n\n",
        ),
        Lang::Sql => s.push_str("-- Migration V42: ledger reconciliation tables\n-- Author: data-platform\n\nBEGIN;\n\n"),
    }

    let mut n = 0usize;
    for c in chapters {
        let title = one_line(&c.title);
        match lang {
            Lang::Python => s.push_str(&format!("# ---- {title} ----\n\n")),
            Lang::TypeScript => s.push_str(&format!("// ---- {} ----\n\n", clean_c(&title))),
            Lang::Java => s.push_str(&format!("    // ---- {} ----\n\n", clean_c(&title))),
            Lang::Sql => s.push_str(&format!("-- ======== {title} ========\n\n")),
        }
        for group in c.paragraphs.chunks(3) {
            n += 1;
            let noun = *rng.pick(&NOUNS);
            let k = rng.range(11, 98);
            let variant = rng.range(0, 2);
            match lang {
                Lang::Python => {
                    let f = format!("process_{noun}_{n:03}");
                    // Docstring thô (r"""): sách có thể chứa dấu gạch chéo ngược.
                    s.push_str(&format!("def {f}(records: list[dict]) -> list[dict]:\n    r\"\"\"\n"));
                    push_prefixed(&mut s, &doc_lines(group, 76, &clean_py), "    ");
                    s.push_str("    \"\"\"\n");
                    s.push_str(&match variant {
                        0 => format!("    result: list[dict] = []\n    for record in records:\n        if not record.get(\"active\", True):\n            continue\n        record[\"amount\"] = round(float(record.get(\"amount\", 0)) * 1.{k:02}, 2)\n        result.append(record)\n    return result\n"),
                        1 => format!("    seen: set[str] = set()\n    result: list[dict] = []\n    for record in records:\n        key = str(record.get(\"id\", \"\"))\n        if key in seen:\n            continue\n        seen.add(key)\n        result.append({{**record, \"batch\": {k}}})\n    logger.debug(\"{f}: kept %d of %d\", len(result), len(records))\n    return result\n"),
                        _ => format!("    threshold = {k} * 1000\n    result = [r for r in records if float(r.get(\"amount\", 0)) >= threshold]\n    result.sort(key=lambda r: r.get(\"date\", \"\"))\n    logger.info(\"{f}: %d records above threshold\", len(result))\n    return result\n"),
                    });
                    s.push_str("\n\n");
                }
                Lang::TypeScript => {
                    s.push_str("/**\n");
                    push_prefixed(&mut s, &doc_lines(group, 76, &clean_c), " * ");
                    s.push_str(" */\n");
                    s.push_str(&format!("export async function handle{}{n:03}(req: Request): Promise<Response> {{\n", cap(noun)));
                    s.push_str(&match variant {
                        0 => format!("  const body = (await req.json()) as {{ items?: unknown[] }};\n  const items = Array.isArray(body.items) ? body.items : [];\n  const filtered = items.filter((item) => item != null);\n  return new Response(JSON.stringify({{ count: filtered.length, batch: {k} }}), {{\n    status: 200,\n    headers: {{ \"Content-Type\": \"application/json\" }},\n  }});\n"),
                        1 => format!("  const url = new URL(req.url);\n  const page = Number(url.searchParams.get(\"page\") ?? \"1\");\n  const size = {k};\n  const offset = (page - 1) * size;\n  return new Response(JSON.stringify({{ offset, size }}), {{ status: 200 }});\n"),
                        _ => format!("  const payload = await req.json();\n  if (!payload || typeof payload !== \"object\") {{\n    return new Response(\"bad request\", {{ status: 400 }});\n  }}\n  const retries = {k} % 5;\n  return new Response(JSON.stringify({{ ok: true, retries }}), {{ status: 200 }});\n"),
                    });
                    s.push_str("}\n\n");
                }
                Lang::Java => {
                    s.push_str("    /**\n");
                    push_prefixed(&mut s, &doc_lines(group, 72, &clean_c), "     * ");
                    s.push_str("     */\n");
                    s.push_str(&format!("    public List<Record> reconcile{}{n:03}(List<Record> input) {{\n", cap(noun)));
                    s.push_str(&match variant {
                        0 => format!("        List<Record> result = new ArrayList<>();\n        for (Record r : input) {{\n            if (r.getAmount() > {k}) {{\n                result.add(r);\n            }}\n        }}\n        return result;\n"),
                        1 => format!("        List<Record> result = new ArrayList<>(input.size());\n        int limit = {k};\n        for (int i = 0; i < input.size() && i < limit; i++) {{\n            result.add(input.get(i));\n        }}\n        return result;\n"),
                        _ => format!("        if (input == null || input.isEmpty()) {{\n            return new ArrayList<>();\n        }}\n        List<Record> result = new ArrayList<>(input);\n        result.removeIf(r -> r.getAmount() < {k});\n        return result;\n"),
                    });
                    s.push_str("    }\n\n");
                }
                Lang::Sql => {
                    push_prefixed(&mut s, &doc_lines(group, 90, &clean_sql), "-- ");
                    let t = format!("ledger_{noun}_{n:03}");
                    s.push_str(&format!("CREATE TABLE IF NOT EXISTS {t} (\n  id BIGINT PRIMARY KEY,\n  account_code VARCHAR(32) NOT NULL,\n  amount NUMERIC(18,2) NOT NULL DEFAULT 0,\n  created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP\n);\n"));
                    if variant != 1 {
                        s.push_str(&format!(
                            "INSERT INTO {t} (id, account_code, amount) VALUES ({n}, 'CP-2026-{n:04}', {}.00);\n",
                            rng.range(100, 99_999)
                        ));
                    }
                    if variant != 0 {
                        s.push_str(&format!("CREATE INDEX IF NOT EXISTS idx_{t}_account ON {t} (account_code);\n"));
                    }
                    s.push('\n');
                }
            }
        }
    }
    match lang {
        Lang::Java => s.push_str("}\n"),
        Lang::Sql => s.push_str("COMMIT;\n"),
        _ => {}
    }
    write_text(out, &s)
}

// ───────────────────────── Log ─────────────────────────

pub fn log(book: &Book, chapters: &[ResolvedChapter], out: &Path) -> Result<()> {
    let mut rng = Rng::new(&book.id, "log");
    let mut t = NaiveDate::from_ymd_opt(2026, 11, 29).unwrap().and_hms_milli_opt(9, 15, 2, 341).unwrap();
    let loggers = ["c.v.sync.LedgerProcessor", "c.v.sync.BatchScheduler", "c.v.io.ExportWriter", "c.v.db.PoolMonitor"];
    let extra = [
        ("DEBUG", "Connection pool: active=3 idle=5 waiting=0"),
        ("DEBUG", "Cache hit ratio 0.94 (region=ledger)"),
        ("WARN", "Slow query detected (412 ms): SELECT * FROM ledger_entry"),
        ("WARN", "Retrying after transient error (attempt 2/3)"),
    ];
    let mut s = String::new();
    let line = |s: &mut String, rng: &mut Rng, t: &mut NaiveDateTime, level: &str, logger: &str, msg: &str| {
        *t += Duration::milliseconds(rng.range(200, 3000) as i64);
        let worker = rng.range(1, 6);
        s.push_str(&format!(
            "{} {:<5} [worker-{}] {} - {}\n",
            t.format("%Y-%m-%d %H:%M:%S%.3f"),
            level,
            worker,
            logger,
            one_line(msg)
        ));
    };
    for c in chapters {
        let lg = *rng.pick(&loggers);
        line(&mut s, &mut rng, &mut t, "INFO", lg, &format!("=== Starting job: {} ===", c.title));
        for p in &c.paragraphs {
            for sent in split_sentences(p) {
                let lg = *rng.pick(&loggers);
                line(&mut s, &mut rng, &mut t, "INFO", lg, &sent);
                if rng.chance(4) {
                    let (lv, m) = *rng.pick(&extra);
                    let lg = *rng.pick(&loggers);
                    line(&mut s, &mut rng, &mut t, lv, lg, m);
                }
            }
        }
    }
    write_text(out, &s)
}

// ───────────────────────── JSON ─────────────────────────

pub fn json(book: &Book, chapters: &[ResolvedChapter], out: &Path) -> Result<()> {
    let mut rng = Rng::new(&book.id, "json");
    let generated =
        format!("2026-11-{:02}T{:02}:{:02}:{:02}Z", rng.range(2, 27), rng.range(7, 18), rng.range(0, 59), rng.range(0, 59));
    let modules: Vec<_> = chapters
        .iter()
        .enumerate()
        .map(|(i, c)| {
            serde_json::json!({
                "id": format!("mod-{:03}", i + 1),
                "name": c.title,
                "enabled": true,
                "retry": 3,
                "description": c.paragraphs,
            })
        })
        .collect();
    let v = serde_json::json!({ "version": "2.4.1", "generatedAt": generated, "modules": modules });
    write_text(out, &(serde_json::to_string_pretty(&v)? + "\n"))
}

// ───────────────────────── EML ─────────────────────────

fn b64(s: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(s.as_bytes())
}

/// Mã hóa header theo RFC 2047, mỗi từ mã hóa ≤ 75 ký tự.
fn encoded_words(s: &str) -> String {
    let mut words = Vec::new();
    let mut cur = String::new();
    for ch in s.chars() {
        if cur.len() + ch.len_utf8() > 36 {
            words.push(b64(&cur));
            cur.clear();
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        words.push(b64(&cur));
    }
    words.iter().map(|w| format!("=?UTF-8?B?{w}?=")).collect::<Vec<_>>().join("\r\n ")
}

pub fn eml(book: &Book, chapters: &[ResolvedChapter], out: &Path) -> Result<()> {
    let mut rng = Rng::new(&book.id, "eml");
    let subject = format!("RE: [Dự án] Cập nhật tiến độ – {}", one_line(&book.title));
    let day = rng.range(2, 27) as u32;
    let date = NaiveDate::from_ymd_opt(2026, 11, day).unwrap();
    let wd = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][date.weekday().num_days_from_monday() as usize];
    let msgid: String = (0..16).map(|_| format!("{:x}", rng.range(0, 15))).collect();
    let mut b = String::new();
    b.push_str("Chào anh/chị,\n\nEm gửi cập nhật tiến độ chi tiết theo từng hạng mục như sau:\n\n");
    for (i, c) in chapters.iter().enumerate() {
        b.push_str(&format!("{}. {}\n\n", i + 1, one_line(&c.title)));
        for p in &c.paragraphs {
            for l in wrap(p, 78) {
                b.push_str(&l);
                b.push('\n');
            }
            b.push('\n');
        }
    }
    b.push_str("Anh/chị xem giúp em và phản hồi trước cuối tuần nhé.\n\nTrân trọng,\nPhòng Kế hoạch\n\n");
    b.push_str("Vào Th 6, 20/11/2026 lúc 16:42, Trần Thị Bích <bich.tran@company.local> đã viết:\n");
    for l in [
        "Chào em,",
        "Nhờ em tổng hợp giúp chị tiến độ các hạng mục trong tuần này,",
        "gửi lại trước 17h thứ Hai để chị đưa vào báo cáo.",
        "Cảm ơn em.",
    ] {
        b.push_str(&format!("> {l}\n"));
    }
    let mut s = String::new();
    s.push_str("MIME-Version: 1.0\r\n");
    s.push_str(&format!(
        "Date: {wd}, {day:02} Nov 2026 {:02}:{:02}:{:02} +0700\r\n",
        rng.range(8, 17),
        rng.range(0, 59),
        rng.range(0, 59)
    ));
    s.push_str(&format!("From: =?UTF-8?B?{}?= <an.nguyen@company.local>\r\n", b64("Nguyễn Văn An")));
    s.push_str(&format!("To: =?UTF-8?B?{}?= <bich.tran@company.local>\r\n", b64("Trần Thị Bích")));
    s.push_str("Cc: ke.hoach@company.local\r\n");
    s.push_str(&format!("Subject: {}\r\n", encoded_words(&subject)));
    s.push_str(&format!("Message-ID: <{msgid}@company.local>\r\n"));
    s.push_str("Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n");
    s.push_str(&b.replace('\n', "\r\n"));
    std::fs::write(out, s)?;
    Ok(())
}

// ───────────────────────── Biên bản họp ─────────────────────────

pub fn minutes(book: &Book, chapters: &[ResolvedChapter], out: &Path) -> Result<()> {
    let mut rng = Rng::new(&book.id, "minutes");
    let mut s = String::new();
    s.push_str(&format!("# Biên bản họp điều phối – {}\n\n", one_line(&book.title)));
    s.push_str("| Thông tin | Chi tiết |\n|---|---|\n");
    s.push_str(&format!(
        "| Thời gian | {:02}/11/2026, {:02}:00 – {:02}:30 |\n",
        rng.range(2, 27),
        rng.range(8, 15),
        rng.range(16, 17)
    ));
    s.push_str("| Địa điểm | Phòng họp 3, tầng 5 (và họp trực tuyến) |\n");
    s.push_str("| Chủ trì | Nguyễn Văn An – Trưởng phòng Kế hoạch |\n");
    s.push_str("| Thư ký | Lê Minh Châu |\n");
    s.push_str("| Thành phần | Phòng Kế toán, Kinh doanh, IT, Hành chính, Marketing |\n\n");
    for (i, c) in chapters.iter().enumerate() {
        s.push_str(&format!("## Mục {}: {}\n\n", i + 1, one_line(&c.title)));
        for p in &c.paragraphs {
            s.push_str(&format!("- {}\n", one_line(p)));
        }
        s.push('\n');
    }
    s.push_str("## Hành động tiếp theo\n\n| STT | Nội dung | Phụ trách | Hạn |\n|---|---|---|---|\n");
    let actions = [
        ("Cập nhật số liệu báo cáo", "Kế toán"),
        ("Rà soát tiến độ các hạng mục", "Kinh doanh"),
        ("Triển khai bản vá hệ thống", "IT"),
        ("Gửi biên bản cho các bên", "Hành chính"),
    ];
    for (i, (what, who)) in actions.iter().enumerate() {
        s.push_str(&format!("| {} | {} | {} | {:02}/12/2026 |\n", i + 1, what, who, rng.range(2, 28)));
    }
    write_text(out, &s)
}

#[cfg(test)]
mod tests {
    use super::csv_field;

    #[test]
    fn csv_field_chan_cong_thuc() {
        for s in ["=1+1", "+cmd", "-2", "@SUM(A1)", "\tx", "\rx"] {
            assert!(csv_field(s).trim_matches('"').starts_with('\''), "{s:?} -> {:?}", csv_field(s));
        }
        assert_eq!(csv_field("=A1"), "'=A1");
        assert_eq!(csv_field("Chương 1"), "Chương 1");
        assert_eq!(csv_field("a,b"), "\"a,b\"");
    }
}
