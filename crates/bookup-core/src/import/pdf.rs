//! PDF: trích lớp chữ có sẵn; trang nào không có chữ (sách scan) thì render
//! thành ảnh và OCR. Chia chương theo mục lục (bookmark) nếu có.

use super::{check_cancel, report, Imported, ProgressFn};
use crate::layout::{self, Block, BlockKind, PageLayout};
use crate::model::Chapter;
use crate::ocr::Ocr;
use crate::pdf_render::PdfRenderer;
use crate::settings::OcrSettings;
use anyhow::{bail, Result};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub fn import(path: &Path, ocr: &OcrSettings, progress: ProgressFn, cancel: &AtomicBool) -> Result<Imported> {
    check_cancel(cancel)?;
    let bytes = std::fs::read(path)?;
    report(progress, "extract", 0, 1, "Đang trích xuất lớp chữ của PDF");

    // pdf-extract có thể panic với PDF lạ -> bắt lại, coi như không có lớp chữ.
    let mut pages: Vec<String> = std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes))
        .ok()
        .and_then(|r| r.ok())
        .unwrap_or_default();

    let lo = lopdf::Document::load_mem(&bytes).ok();
    let lo_pages = lo.as_ref().map(|d| d.get_pages().len()).unwrap_or(0);

    // Chỉ mở renderer (pdfium; Windows dự phòng WinRT) khi thật sự cần OCR trang scan.
    let renderer = PdfRenderer::open(path);
    let render_pages = renderer.as_ref().ok().and_then(|r| r.page_count().ok()).unwrap_or(0) as usize;

    let page_count = pages.len().max(lo_pages).max(render_pages);
    if page_count == 0 {
        bail!("Không đọc được PDF (file hỏng hoặc có mật khẩu)");
    }
    pages.resize(page_count, String::new());
    let mut layouts: Vec<Option<PageLayout>> = vec![None; page_count];

    // Trang có lớp chữ: nếu pdfium cho vị trí chữ thì dùng cùng cách dựng đoạn/chương như trang OCR.
    if let Ok(r) = renderer.as_ref() {
        for (i, layout) in layouts.iter_mut().enumerate().take(page_count) {
            *layout = r.text_layout(i as u32).filter(|l| l.lines.len() >= 3);
        }
    }

    let min_chars = ocr.min_chars_per_page.max(1);
    let need_ocr: Vec<usize> =
        (0..page_count).filter(|&i| pages[i].chars().filter(|c| !c.is_whitespace()).count() < min_chars).collect();

    // Trang có lớp chữ nhưng quá tệ (OCR sẵn của bản scan, thường là bìa/hoa văn): OCR lại nếu có engine.
    let redo: Vec<usize> =
        (0..page_count).filter(|i| !need_ocr.contains(i) && layouts[*i].as_ref().is_some_and(layout::needs_reocr)).collect();

    let mut ocr_pages = 0;
    if !need_ocr.is_empty() || !redo.is_empty() {
        let mostly_scanned = need_ocr.len() * 2 > page_count;
        match Ocr::from_settings(ocr) {
            Ok(engine) => match renderer.as_ref() {
                Ok(r) => {
                    let order: Vec<usize> = need_ocr.iter().chain(redo.iter()).copied().collect();
                    let total = order.len();
                    let results = ocr_run(r, &engine, &order, progress, cancel)?;
                    for (n, (&i, fresh)) in order.iter().zip(results).enumerate() {
                        if n < need_ocr.len() {
                            layouts[i] = Some(fresh?);
                            ocr_pages += 1;
                        } else if let Ok(new) = fresh {
                            // Trang đã có lớp chữ: chỉ thay khi kết quả OCR rõ ràng tốt hơn.
                            let old_q = layouts[i].as_ref().map_or(0.0, |l| layout::layout_quality(l).1);
                            if layout::layout_quality(&new).1 > old_q + 0.1 {
                                layouts[i] = Some(new);
                                ocr_pages += 1;
                            }
                        }
                    }
                    report(progress, "ocr", total, total, "Đã OCR xong");
                }
                Err(e) if mostly_scanned => bail!("Không render được trang PDF để OCR: {e:#}"),
                Err(_) => {}
            },
            // Chỉ vài trang trống (bìa, trang trắng) thì bỏ qua; sách scan thì báo lỗi.
            Err(e) if mostly_scanned => return Err(e),
            Err(_) => {}
        }
    }

    report(progress, "layout", 0, 1, "Đang dựng lại đoạn văn và chương");
    strip_running_lines(&mut pages);

    let title = lo.as_ref().and_then(info_title);
    let author = lo.as_ref().and_then(info_author);
    let toc = lo.as_ref().map(read_toc).unwrap_or_default();

    let chapters = if layouts.iter().any(Option::is_some) {
        // Có trang OCR: dựng đoạn/chương từ bố cục (thụt dòng, cỡ chữ, khoảng cách) thay vì đoán theo độ dài dòng.
        let blocks = page_blocks(&pages, &layouts);
        if toc.len() >= 2 {
            chapters_from_toc_blocks(&blocks, &toc, page_count)
        } else if let Some(c) = layout::chapters_from_blocks(&blocks, title.as_deref().unwrap_or("Toàn văn")) {
            c
        } else {
            chapters_by_page_groups(page_count, |s, e| layout::paragraphs_in_pages(&blocks, s, e, None))
        }
    } else if toc.len() >= 2 {
        chapters_from_toc(&pages, &toc)
    } else {
        let all = pages.join(
            "
",
        );
        let paragraphs = crate::text::lines_to_paragraphs(&all);
        let by_heading = crate::text::detect_chapters(paragraphs.clone(), title.as_deref().unwrap_or("Toàn văn"));
        if by_heading.len() >= 2 && by_heading.iter().all(|c| !c.title.starts_with("Phần ")) {
            by_heading
        } else {
            // Không có mục lục lẫn tiêu đề: chia mỗi 10 trang.
            chapters_by_page_groups(page_count, |s, e| {
                crate::text::lines_to_paragraphs(&pages[s..e].join(
                    "
",
                ))
            })
        }
    };

    Ok(Imported { title, author, chapters, ocr_pages })
}

/// OCR các trang `order` (0-based). pdfium render tuần tự trên luồng này, PNG đi qua kênh có đệm tới các luồng
/// worker (Tesseract chạy song song, mỗi tiến trình 1 luồng OpenMP). Kết quả trả về theo đúng thứ tự `order`;
/// kiểm tra hủy trước mỗi trang, tiến độ báo theo số trang đã xong.
fn ocr_run(
    r: &PdfRenderer,
    engine: &Ocr,
    order: &[usize],
    progress: ProgressFn,
    cancel: &AtomicBool,
) -> Result<Vec<Result<PageLayout>>> {
    use std::sync::{mpsc, Arc, Mutex};
    let total = order.len();
    let width = engine.parallelism().min(total).max(1);
    let parallel = width > 1;
    let mut results: Vec<Option<Result<PageLayout>>> = (0..total).map(|_| None).collect();
    let mut finished = 0usize;
    let mut cancelled = false;
    let name = engine.name();
    std::thread::scope(|scope| {
        let (job_tx, job_rx) = mpsc::sync_channel::<(usize, Vec<u8>)>(width);
        let job_rx = Arc::new(Mutex::new(job_rx));
        let (res_tx, res_rx) = mpsc::channel::<(usize, Result<PageLayout>)>();
        for _ in 0..width {
            let (job_rx, res_tx) = (job_rx.clone(), res_tx.clone());
            scope.spawn(move || loop {
                let job = job_rx.lock().unwrap_or_else(|e| e.into_inner()).recv();
                let Ok((n, png)) = job else { break };
                // Đã hủy: bỏ các trang còn trong hàng đợi thay vì OCR nốt.
                if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                if res_tx.send((n, engine.recognize_layout_png_with(&png, parallel))).is_err() {
                    break;
                }
            });
        }
        drop(res_tx);
        let mut record = |(n, res): (usize, Result<PageLayout>), finished: &mut usize| {
            results[n] = Some(res);
            *finished += 1;
            report(
                progress,
                "ocr",
                *finished,
                total,
                format!("OCR trang {} ({}/{}) bằng {}", order[n] + 1, *finished, total, name),
            );
        };
        for (n, &i) in order.iter().enumerate() {
            // Ghi nhận trang vừa xong trước (người dùng có thể bấm Hủy ngay trong báo tiến độ), rồi mới kiểm hủy.
            while let Ok(done) = res_rx.try_recv() {
                record(done, &mut finished);
            }
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                cancelled = true;
                break;
            }
            match r.render_png(i as u32, 2000) {
                Ok(png) => {
                    if job_tx.send((n, png)).is_err() {
                        break;
                    }
                }
                Err(e) => record((n, Err(e)), &mut finished),
            }
        }
        drop(job_tx);
        while let Ok(done) = res_rx.recv() {
            record(done, &mut finished);
        }
    });
    if cancelled {
        check_cancel(cancel)?;
    }
    Ok(results.into_iter().map(|r| r.unwrap_or_else(|| Err(anyhow::anyhow!("trang OCR không có kết quả")))).collect())
}

/// Chia mỗi 10 trang một chương ("Trang 1–10"); `paragraphs(start, end)` trả các đoạn của trang [start, end) (0-based).
fn chapters_by_page_groups(page_count: usize, paragraphs: impl Fn(usize, usize) -> Vec<String>) -> Vec<Chapter> {
    let mut chapters = Vec::new();
    let mut start = 0;
    while start < page_count {
        let end = (start + 10).min(page_count);
        let paragraphs = paragraphs(start, end);
        if !paragraphs.is_empty() {
            chapters.push(Chapter { title: format!("Trang {}–{}", start + 1, end), paragraphs });
        }
        start = end;
    }
    chapters
}

/// Khối nội dung của cả tài liệu: các trang OCR dựng từ bố cục (liền nhau thì nối đoạn qua trang),
/// trang có lớp chữ dùng cách ghép dòng cũ theo từng trang.
fn page_blocks(pages: &[String], layouts: &[Option<PageLayout>]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < pages.len() {
        if layouts[i].is_some() {
            let run: Vec<PageLayout> = layouts[i..].iter().map_while(|l| l.clone()).collect();
            blocks.extend(layout::build_blocks(&run, i));
            i += run.len();
        } else {
            for text in crate::text::lines_to_paragraphs(&pages[i]) {
                blocks.push(Block { kind: BlockKind::Paragraph, text, page: i });
            }
            i += 1;
        }
    }
    blocks
}

fn chapters_from_toc_blocks(blocks: &[Block], toc: &[(String, usize)], page_count: usize) -> Vec<Chapter> {
    let mut chapters = Vec::new();
    let first = toc[0].1.saturating_sub(1).min(page_count);
    if first > 0 {
        let paragraphs = layout::paragraphs_in_pages(blocks, 0, first, None);
        if !paragraphs.is_empty() {
            chapters.push(Chapter { title: "Mở đầu".into(), paragraphs });
        }
    }
    for (k, (title, start)) in toc.iter().enumerate() {
        let s = start.saturating_sub(1).min(page_count);
        let e = toc.get(k + 1).map(|n| n.1.saturating_sub(1)).unwrap_or(page_count).min(page_count);
        if s >= e {
            continue;
        }
        let paragraphs = layout::paragraphs_in_pages(blocks, s, e, Some(title));
        if !paragraphs.is_empty() {
            chapters.push(Chapter { title: title.clone(), paragraphs });
        }
    }
    chapters
}

/// Bỏ header/footer lặp lại (tên sách, tên chương, số trang) ở đầu/cuối mỗi trang.
fn strip_running_lines(pages: &mut [String]) {
    if pages.len() < 6 {
        return;
    }
    let key = |l: &str| -> String { l.chars().filter(|c| !c.is_ascii_digit()).collect::<String>().trim().to_lowercase() };
    let mut freq: HashMap<String, usize> = HashMap::new();
    for p in pages.iter() {
        let lines: Vec<&str> = p.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        let mut seen = HashSet::new();
        for l in lines.iter().take(2).chain(lines.iter().rev().take(2)) {
            let k = key(l);
            if !k.is_empty() && seen.insert(k.clone()) {
                *freq.entry(k).or_default() += 1;
            }
        }
    }
    let threshold = (pages.len() / 3).max(3);
    let frequent: HashSet<String> = freq.into_iter().filter(|(_, n)| *n >= threshold).map(|(k, _)| k).collect();
    if frequent.is_empty() {
        return;
    }
    for p in pages.iter_mut() {
        let lines: Vec<&str> = p.lines().collect();
        let non_empty: Vec<usize> = lines.iter().enumerate().filter(|(_, l)| !l.trim().is_empty()).map(|(i, _)| i).collect();
        let edge: HashSet<usize> = non_empty.iter().take(2).chain(non_empty.iter().rev().take(2)).copied().collect();
        let kept: Vec<&str> = lines
            .iter()
            .enumerate()
            .filter(|(i, l)| !(edge.contains(i) && frequent.contains(&key(l.trim()))))
            .map(|(_, l)| *l)
            .collect();
        *p = kept.join("\n");
    }
}

/// (tiêu đề, trang bắt đầu 1-based) của các mục cấp cao nhất.
fn read_toc(doc: &lopdf::Document) -> Vec<(String, usize)> {
    let Ok(toc) = doc.get_toc() else { return vec![] };
    let min_level = toc.toc.iter().map(|t| t.level).min().unwrap_or(1);
    let mut entries: Vec<(String, usize)> =
        toc.toc.iter().filter(|t| t.level == min_level && t.page > 0).map(|t| (crate::text::clean(&t.title), t.page)).collect();
    entries.sort_by_key(|e| e.1);
    entries.dedup_by_key(|e| e.1);
    entries
}

fn chapters_from_toc(pages: &[String], toc: &[(String, usize)]) -> Vec<Chapter> {
    let mut chapters = Vec::new();
    let first = toc[0].1.saturating_sub(1).min(pages.len());
    if first > 0 {
        let paragraphs = crate::text::lines_to_paragraphs(&pages[..first].join("\n"));
        if !paragraphs.is_empty() {
            chapters.push(Chapter { title: "Mở đầu".into(), paragraphs });
        }
    }
    for (k, (title, start)) in toc.iter().enumerate() {
        let s = start.saturating_sub(1).min(pages.len());
        let e = toc.get(k + 1).map(|n| n.1.saturating_sub(1)).unwrap_or(pages.len()).min(pages.len());
        if s >= e {
            continue;
        }
        let mut paragraphs = crate::text::lines_to_paragraphs(&pages[s..e].join("\n"));
        // Bỏ dòng tiêu đề lặp ở đầu chương.
        if paragraphs.first().is_some_and(|p| p.eq_ignore_ascii_case(title)) {
            paragraphs.remove(0);
        }
        if !paragraphs.is_empty() {
            chapters.push(Chapter { title: title.clone(), paragraphs });
        }
    }
    chapters
}

fn info_string(doc: &lopdf::Document, key: &[u8]) -> Option<String> {
    let info = doc.trailer.get(b"Info").ok()?;
    let dict = match info {
        lopdf::Object::Reference(id) => doc.get_dictionary(*id).ok()?,
        lopdf::Object::Dictionary(d) => d,
        _ => return None,
    };
    let raw = match dict.get(key).ok()? {
        lopdf::Object::String(bytes, _) => bytes.clone(),
        lopdf::Object::Reference(id) => match doc.get_object(*id).ok()? {
            lopdf::Object::String(bytes, _) => bytes.clone(),
            _ => return None,
        },
        _ => return None,
    };
    let s = if raw.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = raw[2..].as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        raw.iter().map(|&b| b as char).collect()
    };
    let s = crate::text::clean(&s);
    (s.chars().count() > 1 && !s.to_lowercase().starts_with("microsoft word")).then_some(s)
}

fn info_title(doc: &lopdf::Document) -> Option<String> {
    info_string(doc, b"Title")
}

fn info_author(doc: &lopdf::Document) -> Option<String> {
    info_string(doc, b"Author")
}
