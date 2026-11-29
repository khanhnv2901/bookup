//! `bookup` — CLI để kiểm thử lõi BookUp mà không cần giao diện.

use anyhow::{bail, Context, Result};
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
        /// google | claude | openai (mặc định theo cài đặt)
        #[arg(long)]
        provider: Option<String>,
    },
    /// Xuất sách
    Export {
        id: String,
        #[arg(long)]
        format: String,
        #[arg(long, default_value = "original")]
        mode: String,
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
        /// original | translated
        #[arg(long, default_value = "original")]
        mode: String,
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
        Cmd::Translate { id, chapter, provider } => {
            if let Some(p) = provider {
                settings.translator = p;
            }
            let book = lib.load_book(&id)?;
            let translator = translate::Translator::from_settings(&settings)?;
            let mut tr = lib.load_translation(&book, &settings.target_lang);
            let cancel = AtomicBool::new(false);
            let chapters: Vec<usize> = match chapter {
                Some(n) => vec![n],
                None => (0..book.chapters.len()).collect(),
            };
            eprintln!("Dịch bằng {}", translator.provider_name());
            for c in chapters {
                translate::translate_chapter(&lib, &book, &mut tr, c, &translator, &cancel, &|d, t| {
                    eprintln!("chương {c}: {d}/{t} đoạn");
                })
                .await?;
            }
            println!("Đã dịch {} đoạn; lưu tại {}", tr.translated_count(), lib.root().display());
        }
        Cmd::Export { id, format, mode, output } => {
            let mode: ContentMode = mode.parse()?;
            let book = lib.load_book(&id)?;
            let tr = lib.load_translation(&book, &settings.target_lang);
            export::export(&book, Some(&tr), mode, &format, &output)?;
            println!("{}", output.display());
        }
        Cmd::Speak { id, chapter, voice, mode, output } => {
            let mode: ContentMode = mode.parse()?;
            let book = lib.load_book(&id)?;
            let tr = lib.load_translation(&book, &settings.target_lang);
            if mode == ContentMode::Bilingual {
                bail!("speak chỉ hỗ trợ original hoặc translated");
            }
            let all = bookup_core::model::resolve_content(&book, Some(&tr), mode);
            let c = all.get(chapter).with_context(|| format!("không có chương {chapter}"))?;
            let voice = voice.unwrap_or_else(|| {
                if mode == ContentMode::Original {
                    settings.tts_voice_original.clone()
                } else {
                    settings.tts_voice.clone()
                }
            });
            let svc = tts::VieneuService::new(lib.root(), &settings);
            let started = std::time::Instant::now();
            let result = tts::synthesize_long_with(&settings, &svc, &c.paragraphs, &voice, &|d, t| {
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
        Cmd::OcrStatus => print_json(&ocr::status(&settings.ocr))?,
        Cmd::Formats => {
            for f in export::formats() {
                println!("{:<8} {:<9} .{:<5} {}", f.id, f.group, f.ext, f.description);
            }
        }
    }
    Ok(())
}
