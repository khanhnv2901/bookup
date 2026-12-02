//! `bookup` — CLI để kiểm thử lõi BookUp mà không cần giao diện.

use anyhow::{Context, Result};
use bookup_core::{export, import, library::Library, ocr, translate, tts, ContentMode};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

#[derive(Parser)]
#[command(name = "bookup", version, about = "BookUp CLI: nhập, dịch, nghe, xuất sách")]
struct Cli {
    /// Thư mục thư viện (mặc định giống app: %APPDATA%\BookUp)
    #[arg(long, global = true)]
    library: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Nhập một file sách hoặc thư mục ảnh; in BookMeta (JSON)
    Import { path: PathBuf },
    /// Đọc từ link (bài báo / truyện chữ): `--chain N` lấy N chương theo "chương sau", `--toc` lấy cả mục lục (hoặc `--from/--to`), `--preview` chỉ xem trước
    ImportUrl {
        url: String,
        #[arg(long)]
        chain: Option<usize>,
        #[arg(long)]
        toc: bool,
        #[arg(long)]
        from: Option<usize>,
        #[arg(long)]
        to: Option<usize>,
        #[arg(long)]
        preview: bool,
    },
    /// Lấy chương mới cho sách web đã có
    UpdateUrl {
        id: String,
        #[arg(long)]
        max: Option<usize>,
    },
    /// Liệt kê thư viện
    List,
    /// In nội dung (hoặc một chương) ra stdout
    Show {
        id: String,
        #[arg(long)]
        chapter: Option<usize>,
    },
    /// Dịch một chương (--chapter) hoặc cả sách
    Translate {
        id: String,
        #[arg(long)]
        chapter: Option<usize>,
        /// google | claude | gemini | openai | vieneu (mặc định theo cài đặt)
        #[arg(long)]
        provider: Option<String>,
        /// Ngôn ngữ đích (en | vi | ...); mặc định: sách tiếng Việt → en, sách khác → vi (hoặc lựa chọn riêng của sách)
        #[arg(long)]
        to: Option<String>,
    },
    /// Quản lý khóa API trong kho mật khẩu hệ điều hành: status | set <tên> (đọc khóa từ stdin) | clear <tên>; tên: claude | gemini | openai | vieneu
    Key { action: String, name: Option<String> },
    /// Xuất sách
    Export {
        id: String,
        #[arg(long)]
        format: String,
        /// original | translated | bilingual
        #[arg(long, default_value = "original")]
        mode: String,
        /// Bản dịch nào dùng cho translated/bilingual (en | vi | ...); mặc định theo ngôn ngữ đích của sách
        #[arg(long)]
        lang: Option<String>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Tạo sách nói (MP3 với VieNeu, WAV với giọng Windows) cho một chương
    Speak {
        id: String,
        #[arg(long)]
        chapter: usize,
        #[arg(long)]
        voice: Option<String>,
        /// original | translated | bilingual
        #[arg(long, default_value = "original")]
        mode: String,
        /// Bản dịch nào dùng cho translated/bilingual; mặc định theo ngôn ngữ đích của sách
        #[arg(long)]
        lang: Option<String>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Trạng thái OCR
    OcrStatus,
    /// Cài môi trường VieNeu-TTS (venv + gói vieneu) vào thư mục dữ liệu
    VieneuSetup,
    /// Trạng thái VieNeu; thêm --voices để khởi động sidecar và liệt kê giọng
    VieneuStatus {
        #[arg(long)]
        voices: bool,
    },
    /// Liệt kê định dạng xuất
    Formats,
    /// Sổ từ vựng: list | due | add | export (dữ liệu ở <thư viện>/vocab.json)
    Vocab {
        #[command(subcommand)]
        cmd: VocabCmd,
    },
}

#[derive(Subcommand)]
enum VocabCmd {
    /// Liệt kê cả sổ (JSON)
    List,
    /// Liệt kê từ đến hạn ôn hôm nay (JSON)
    Due,
    /// Lưu một từ (không gọi mạng trừ khi có --lookup)
    Add {
        term: String,
        /// Câu chứa từ (ví dụ)
        #[arg(long)]
        sentence: Option<String>,
        #[arg(long)]
        meaning: Option<String>,
        /// Ngôn ngữ của từ
        #[arg(long, default_value = "en")]
        lang: String,
        /// Tra nghĩa bằng dịch vụ dịch đã cấu hình (có thể gọi mạng)
        #[arg(long)]
        lookup: bool,
    },
    /// Xuất ra stdout hoặc --output: csv | anki
    Export {
        #[arg(long, default_value = "csv")]
        format: String,
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

fn main() {
    let cli = Cli::parse();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime");
    if let Err(e) = rt.block_on(run(cli)) {
        eprintln!("Lỗi: {e:#}");
        std::process::exit(1);
    }
}

fn print_json<T: serde::Serialize>(v: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

async fn run(cli: Cli) -> Result<()> {
    let lib = Library::open(cli.library.clone().unwrap_or_else(Library::configured_root))?;
    let mut settings = lib.load_settings();
    match cli.cmd {
        Cmd::Import { path } => {
            let ocr_settings = settings.ocr.clone();
            let book = tokio::task::spawn_blocking(move || {
                import::import_file(&path, &ocr_settings, &|p| {
                    eprintln!("[{}] {}/{} {}", p.stage, p.current, p.total, p.message);
                })
            })
            .await??;
            lib.save_book(&book)?;
            print_json(&lib.meta(&book))?;
        }
        Cmd::ImportUrl { url, chain, toc, from, to, preview } => {
            use bookup_core::web;
            let fetcher = web::Fetcher::new(Default::default());
            if preview {
                print_json(&web::preview(&fetcher, &url).await?)?;
                return Ok(());
            }
            if let Some(id) = lib.find_web_book(&url) {
                eprintln!("Link này đã có trong thư viện: {id}");
                print_json(&lib.meta(&lib.load_book(&id)?))?;
                return Ok(());
            }
            let mode = if toc || from.is_some() || to.is_some() {
                web::Mode::Toc { from: from.unwrap_or(1), to: to.unwrap_or(web::chain::HARD_MAX) }
            } else if let Some(n) = chain {
                web::Mode::Chain { max: n }
            } else {
                web::Mode::Single
            };
            let out = web::import(&fetcher, &url, mode, &|p| eprintln!("[{}] {}/{} {}", p.stage, p.current, p.total, p.message))
                .await?;
            if let Some(n) = &out.notice {
                eprintln!("Lưu ý: {n}");
            }
            lib.save_book(&out.book)?;
            print_json(&lib.meta(&out.book))?;
        }
        Cmd::UpdateUrl { id, max } => {
            use bookup_core::web;
            let fetcher = web::Fetcher::new(Default::default());
            let book = lib.load_book(&id)?;
            let out =
                web::update(&fetcher, book, max, &|p| eprintln!("[{}] {}/{} {}", p.stage, p.current, p.total, p.message)).await?;
            if let Some(n) = &out.notice {
                eprintln!("Lưu ý: {n}");
            }
            if out.added > 0 {
                lib.save_book(&out.book)?;
            }
            eprintln!("Thêm {} chương mới", out.added);
            print_json(&lib.meta(&out.book))?;
        }
        Cmd::List => print_json(&lib.list()?)?,
        Cmd::Show { id, chapter } => {
            let book = lib.load_book(&id)?;
            match chapter {
                Some(n) => {
                    let c = book
                        .chapters
                        .get(n)
                        .with_context(|| format!("sách chỉ có {} chương (đánh số từ 0)", book.chapters.len()))?;
                    println!("# {}\n", c.title);
                    for p in &c.paragraphs {
                        println!("{p}\n");
                    }
                }
                None => {
                    println!("{} — {}", book.title, book.author.as_deref().unwrap_or("(không rõ tác giả)"));
                    for (i, c) in book.chapters.iter().enumerate() {
                        println!("{i:>3}. {} ({} đoạn)", c.title, c.paragraphs.len());
                    }
                }
            }
        }
        Cmd::Translate { id, chapter, provider, to } => {
            if let Some(p) = provider {
                settings.translator = p;
            }
            let book = lib.load_book(&id)?;
            let book_lang = book.detect_language();
            let target = to.map(|l| bookup_core::text::lang_base(&l)).unwrap_or_else(|| lib.target_for(&book, &settings));
            anyhow::ensure!(
                book_lang.as_deref() != Some(target.as_str()),
                "sách đã là tiếng {target}; hãy chọn ngôn ngữ đích khác bằng --to"
            );
            let translator = translate::Translator::from_settings(&settings)?.with_langs(book_lang.as_deref(), &target);
            let mut tr = lib.load_translation(&book, &target);
            let cancel = AtomicBool::new(false);
            let chapters: Vec<usize> = match chapter {
                Some(n) => vec![n],
                None => (0..book.chapters.len()).collect(),
            };
            eprintln!("Dịch {} → {target} bằng {}", book_lang.as_deref().unwrap_or("?"), translator.provider_name());
            for c in chapters {
                translate::translate_chapter(&lib, &book, &mut tr, c, &translator, &cancel, &|d, t| {
                    eprintln!("chương {c}: {d}/{t} đoạn");
                })
                .await?;
            }
            println!("Đã dịch {} đoạn; lưu tại {}", tr.translated_count(), lib.root().display());
        }
        Cmd::Export { id, format, mode, lang, output } => {
            let mode: ContentMode = mode.parse()?;
            let book = lib.load_book(&id)?;
            let lang = lang.map(|l| bookup_core::text::lang_base(&l)).unwrap_or_else(|| lib.target_for(&book, &settings));
            let tr = lib.load_translation(&book, &lang);
            let cover = if format == "azw3" { lib.ensure_cover(&id).ok().flatten() } else { None };
            export::export_with_cover(&book, Some(&tr), mode, &format, &output, cover.as_deref())?;
            println!("{}", output.display());
        }
        Cmd::Speak { id, chapter, voice, mode, lang, output } => {
            let mode: ContentMode = mode.parse()?;
            let book = lib.load_book(&id)?;
            let lang = lang.map(|l| bookup_core::text::lang_base(&l)).unwrap_or_else(|| lib.target_for(&book, &settings));
            let tr = lib.load_translation(&book, &lang);
            let all = bookup_core::model::resolve_content(&book, Some(&tr), mode);
            let c = all.get(chapter).with_context(|| format!("không có chương {chapter}"))?;
            let book_lang = book.detect_language();
            let langs = tts::chapter_langs(book_lang.as_deref(), &lang, mode, &c.paragraphs);
            let voice = voice.unwrap_or_default();
            let svc = tts::VieneuService::new(lib.root(), &settings);
            let started = std::time::Instant::now();
            let result = tts::synthesize_long_with(&settings, &svc, &c.paragraphs, &voice, &langs, &|d, t| {
                eprintln!("  đoạn {d}/{t}");
                true
            })
            .await;
            svc.shutdown();
            let audio = result?;
            std::fs::write(&output, &audio.bytes)?;
            println!(
                "{} ({} byte, {}, {:.1} giây)",
                output.display(),
                audio.bytes.len(),
                audio.mime,
                started.elapsed().as_secs_f64()
            );
        }
        Cmd::VieneuSetup => {
            let root = lib.root().to_path_buf();
            tokio::task::spawn_blocking(move || tts::vieneu::setup(&root, |l| println!("{l}"))).await??;
        }
        Cmd::VieneuStatus { voices } => {
            let svc = tts::VieneuService::new(lib.root(), &settings);
            if voices {
                let v = svc.voices().await?;
                for x in &v {
                    println!("{}\t{}{}", x.id, x.label, if x.custom { "\t(của bạn)" } else { "" });
                }
            }
            print_json(&svc.status().await)?;
            svc.shutdown();
        }
        Cmd::Key { action, name } => {
            use bookup_core::secrets::{self, KeyId};
            let id = || name.as_deref().and_then(KeyId::parse).context("cần tên khóa: claude | gemini | openai | vieneu");
            match action.as_str() {
                "status" => {
                    for k in KeyId::ALL {
                        let st = secrets::status(k, settings.key_field(k));
                        println!(
                            "{:<8} {}",
                            k.entry().trim_end_matches("_api_key"),
                            if st.saved {
                                format!("đã lưu {} ({:?})", st.hint, st.storage.unwrap())
                            } else {
                                "chưa có".into()
                            }
                        );
                    }
                }
                "set" => {
                    let k = id()?;
                    let mut v = String::new();
                    std::io::stdin().read_line(&mut v)?;
                    anyhow::ensure!(
                        !v.trim().is_empty(),
                        "khóa trống (dán khóa rồi Enter, hoặc: echo KHÓA | bookup key set gemini)"
                    );
                    let st = secrets::save(k, &v, &mut settings);
                    lib.save_settings(&settings)?;
                    eprintln!("Đã lưu ({st:?}).");
                }
                "clear" => {
                    secrets::delete(id()?, &mut settings);
                    lib.save_settings(&settings)?;
                }
                _ => anyhow::bail!("action phải là status | set | clear"),
            }
        }
        Cmd::OcrStatus => print_json(&ocr::status(&settings.ocr))?,
        Cmd::Vocab { cmd } => {
            use bookup_core::vocab::{self, VocabEntry, VocabExample};
            let now = chrono::Local::now();
            match cmd {
                VocabCmd::List => print_json(&lib.load_vocab()?)?,
                VocabCmd::Due => print_json(&lib.vocab_due(now)?)?,
                VocabCmd::Add { term, sentence, meaning, lang, lookup } => {
                    let mut e = VocabEntry::new(&term, &lang, now);
                    e.meaning = meaning.unwrap_or_default();
                    let sentence = sentence.unwrap_or_default();
                    if !sentence.is_empty() {
                        e.examples.push(VocabExample { sentence: sentence.clone(), ..Default::default() });
                    }
                    if lookup {
                        let to = settings.target_for(Some(&lang), None);
                        let t = translate::Translator::from_settings(&settings)?;
                        let r = vocab::lookup(&t, &term, &sentence, &lang, &to).await?;
                        if e.meaning.is_empty() {
                            e.meaning = r.meaning;
                        }
                        e.detail = r.detail;
                    }
                    print_json(&lib.vocab_add_or_merge(e)?.0)?;
                }
                VocabCmd::Export { format, output } => {
                    let all = lib.load_vocab()?;
                    let text = match format.as_str() {
                        "csv" => vocab::vocab_csv(&all),
                        "anki" => vocab::vocab_anki_tsv(&all),
                        _ => anyhow::bail!("--format phải là csv hoặc anki"),
                    };
                    match output {
                        Some(p) => {
                            std::fs::write(&p, text)?;
                            println!("{}", p.display());
                        }
                        None => print!("{text}"),
                    }
                }
            }
        }
        Cmd::Formats => {
            for f in export::formats() {
                println!("{:<8} {:<9} .{:<5} {}", f.id, f.group, f.ext, f.description);
            }
        }
    }
    Ok(())
}
