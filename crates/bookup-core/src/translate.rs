//! Dịch theo lô đoạn văn. Ba nhà cung cấp:
//! - Google Translate (miễn phí, không cần key)
//! - Claude (Anthropic Messages API, HTTP thô vì Rust chưa có SDK chính thức)
//! - Bất kỳ endpoint kiểu OpenAI (`/chat/completions`): OpenAI, OpenRouter, Ollama, LM Studio...

use crate::settings::Settings;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;

/// Biến môi trường bật nhà cung cấp `fake` (chỉ test).
pub const FAKE_ENV: &str = "BOOKUP_TEST_FAKE_TRANSLATOR";

#[derive(Clone)]
pub enum Provider {
    Google,
    Claude {
        key: String,
        model: String,
    },
    OpenAi {
        base: String,
        key: String,
        model: String,
    },
    /// Chỉ cho test đầu-cuối (cần đặt `BOOKUP_TEST_FAKE_TRANSLATOR`): thêm tiền tố "[<ngôn ngữ>] " vào từng đoạn, không cần mạng.
    Fake,
}

#[derive(Clone)]
pub struct Translator {
    provider: Provider,
    target: String,
    client: reqwest::Client,
}

pub fn language_name(code: &str) -> &'static str {
    match code {
        "vi" => "Vietnamese",
        "en" => "English",
        "zh" | "zh-CN" => "Simplified Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "fr" => "French",
        "de" => "German",
        "es" => "Spanish",
        _ => "Vietnamese",
    }
}

impl Translator {
    pub fn from_settings(s: &Settings) -> Result<Self> {
        let provider = match s.translator.as_str() {
            "claude" => {
                if s.claude_api_key.trim().is_empty() {
                    bail!("Chưa nhập Claude API key trong Cài đặt (hoặc chuyển sang Google miễn phí).");
                }
                Provider::Claude {
                    key: s.claude_api_key.trim().to_string(),
                    model: if s.claude_model.trim().is_empty() {
                        "claude-opus-5-5".into()
                    } else {
                        s.claude_model.trim().to_string()
                    },
                }
            }
            "openai" => {
                if s.openai_model.trim().is_empty() {
                    bail!("Chưa nhập tên model cho endpoint kiểu OpenAI trong Cài đặt.");
                }
                Provider::OpenAi {
                    base: s.openai_base_url.trim().trim_end_matches('/').to_string(),
                    key: s.openai_api_key.trim().to_string(),
                    model: s.openai_model.trim().to_string(),
                }
            }
            "fake" => {
                if std::env::var_os(FAKE_ENV).is_none() {
                    bail!("Nhà cung cấp \"fake\" chỉ dùng trong test (cần đặt biến môi trường {FAKE_ENV}).");
                }
                Provider::Fake
            }
            _ => Provider::Google,
        };
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(600))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) BookUp/0.1")
            .build()?;
        Ok(Self { provider, target: s.target_lang.clone(), client })
    }

    pub fn provider_name(&self) -> &'static str {
        match self.provider {
            Provider::Google => "Google Translate",
            Provider::Claude { .. } => "Claude",
            Provider::OpenAi { .. } => "OpenAI-compatible",
            Provider::Fake => "Fake (test)",
        }
    }

    /// Số ký tự tối đa mỗi lô gửi đi.
    pub fn batch_chars(&self) -> usize {
        match self.provider {
            Provider::Google => 4000,
            _ => 6000,
        }
    }

    /// Chia danh sách (chỉ số, đoạn) thành các lô vừa kích thước.
    pub fn make_batches(&self, items: Vec<(usize, String)>) -> Vec<Vec<(usize, String)>> {
        let max = self.batch_chars();
        let mut out: Vec<Vec<(usize, String)>> = Vec::new();
        let mut cur = Vec::new();
        let mut len = 0;
        for (i, p) in items {
            let l = p.chars().count();
            if !cur.is_empty() && len + l > max {
                out.push(std::mem::take(&mut cur));
                len = 0;
            }
            len += l;
            cur.push((i, p));
        }
        if !cur.is_empty() {
            out.push(cur);
        }
        out
    }

    /// Dịch một lô đoạn văn; kết quả cùng số phần tử, cùng thứ tự.
    pub async fn translate_batch(&self, paragraphs: &[String]) -> Result<Vec<String>> {
        if paragraphs.is_empty() {
            return Ok(vec![]);
        }
        // Đoạn quá dài: cắt nhỏ, dịch riêng, rồi nối lại.
        let max = self.batch_chars();
        if paragraphs.len() == 1 && paragraphs[0].chars().count() > max {
            let mut parts = Vec::new();
            for chunk in crate::text::chunk_text(&paragraphs[0], max) {
                parts.push(self.translate_raw(&[chunk]).await?.remove(0));
            }
            return Ok(vec![parts.join(" ")]);
        }
        match self.translate_raw(paragraphs).await {
            Ok(v) if v.len() == paragraphs.len() => Ok(v),
            Ok(_) | Err(_) if paragraphs.len() > 1 => {
                // Lệch số đoạn hoặc lỗi định dạng: dịch từng đoạn một cho chắc.
                let mut out = Vec::with_capacity(paragraphs.len());
                for p in paragraphs {
                    out.push(Box::pin(self.translate_batch(std::slice::from_ref(p))).await?.remove(0));
                }
                Ok(out)
            }
            Ok(v) => Err(anyhow!("kết quả dịch không khớp ({} != {})", v.len(), paragraphs.len())),
            Err(e) => Err(e),
        }
    }

    async fn translate_raw(&self, paragraphs: &[String]) -> Result<Vec<String>> {
        let mut attempt = 0;
        loop {
            let r = match &self.provider {
                Provider::Google => self.google(paragraphs).await,
                Provider::Claude { key, model } => self.claude(key, model, paragraphs).await,
                Provider::OpenAi { base, key, model } => self.openai(base, key, model, paragraphs).await,
                Provider::Fake => Ok(paragraphs.iter().map(|p| format!("[{}] {p}", self.target)).collect()),
            };
            match r {
                Ok(v) => return Ok(v),
                Err(e) if attempt < 2 && is_retryable(&e) => {
                    attempt += 1;
                    tokio::time::sleep(Duration::from_secs(2u64.pow(attempt))).await;
                }
                Err(e) => return Err(e),
            }
        }
    }

    async fn google(&self, paragraphs: &[String]) -> Result<Vec<String>> {
        // Ghép bằng xuống dòng; Google giữ nguyên ký tự xuống dòng trong kết quả.
        let joined = paragraphs.iter().map(|p| p.replace('\n', " ")).collect::<Vec<_>>().join("\n");
        let url = format!(
            "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={}&dt=t",
            urlencoding::encode(&self.target)
        );
        let resp =
            self.client.post(&url).form(&[("q", joined.as_str())]).send().await.context("không kết nối được Google Translate")?;
        let status = resp.status();
        if !status.is_success() {
            bail!("Google Translate trả lỗi HTTP {status}");
        }
        let v: Value = resp.json().await?;
        let mut text = String::new();
        for seg in v.get(0).and_then(|s| s.as_array()).ok_or_else(|| anyhow!("phản hồi Google không hợp lệ"))? {
            if let Some(t) = seg.get(0).and_then(|t| t.as_str()) {
                text.push_str(t);
            }
        }
        Ok(text.split('\n').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>()).map(|v| {
            if v.len() == paragraphs.len() {
                v
            } else {
                merge_or_keep(v, paragraphs.len())
            }
        })
    }

    fn system_prompt(&self) -> String {
        format!(
            "You are a professional literary translator. Translate every item of the JSON array the user sends into natural, fluent {lang}. \
             Keep the meaning, tone and style of the original; keep proper names consistent; translate idioms by meaning, not word by word; \
             do not add notes, explanations or summaries. Reply with ONLY a JSON array of strings with exactly the same number of items, in the same order.",
            lang = language_name(&self.target)
        )
    }

    async fn claude(&self, key: &str, model: &str, paragraphs: &[String]) -> Result<Vec<String>> {
        let body = json!({
            "model": model,
            "max_tokens": 16000,
            "system": self.system_prompt(),
            "messages": [{"role": "user", "content": serde_json::to_string(paragraphs)?}],
            // Nếu model chính từ chối vì bộ lọc an toàn, server tự chuyển sang model dự phòng.
            "fallbacks": "default",
        });
        let resp = self
            .client
            .post("https://api.anthropic.com/v1/messages")
            .header("x-api-key", key)
            .header("anthropic-version", "2026-10-21")
            .header("anthropic-beta", "server-side-fallback-2026-07-01")
            .json(&body)
            .send()
            .await
            .context("không kết nối được Claude API")?;
        let status = resp.status();
        let v: Value = resp.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let msg = v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("");
            bail!("Claude API lỗi HTTP {status}: {msg}");
        }
        if v.get("stop_reason").and_then(|s| s.as_str()) == Some("refusal") {
            bail!("Claude từ chối dịch đoạn này");
        }
        let text: String = v
            .get("content")
            .and_then(|c| c.as_array())
            .map(|blocks| {
                blocks
                    .iter()
                    .filter(|b| b.get("type").and_then(|t| t.as_str()) == Some("text"))
                    .filter_map(|b| b.get("text").and_then(|t| t.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        parse_json_array(&text)
    }

    async fn openai(&self, base: &str, key: &str, model: &str, paragraphs: &[String]) -> Result<Vec<String>> {
        let body = json!({
            "model": model,
            "messages": [
                {"role": "system", "content": self.system_prompt()},
                {"role": "user", "content": serde_json::to_string(paragraphs)?},
            ],
        });
        let mut req = self.client.post(format!("{base}/chat/completions")).json(&body);
        if !key.is_empty() {
            req = req.bearer_auth(key);
        }
        let resp = req.send().await.context("không kết nối được endpoint dịch")?;
        let status = resp.status();
        let v: Value = resp.json().await.unwrap_or(Value::Null);
        if !status.is_success() {
            let msg = v.pointer("/error/message").and_then(|m| m.as_str()).unwrap_or("");
            bail!("API lỗi HTTP {status}: {msg}");
        }
        let text = v.pointer("/choices/0/message/content").and_then(|c| c.as_str()).unwrap_or("");
        parse_json_array(text)
    }
}

fn is_retryable(e: &anyhow::Error) -> bool {
    let s = e.to_string();
    s.contains("429") || s.contains("HTTP 5") || s.contains("kết nối") || s.contains("timed out")
}

/// Nếu Google trả về nhiều dòng hơn (do tự xuống dòng), không thể căn chính xác -> báo lệch.
fn merge_or_keep(v: Vec<String>, expected: usize) -> Vec<String> {
    if expected == 1 {
        vec![v.join(" ")]
    } else {
        v
    }
}

/// Lấy mảng JSON chuỗi từ câu trả lời của LLM (có thể bọc trong ```json ... ```).
pub fn parse_json_array(text: &str) -> Result<Vec<String>> {
    let start = text.find('[').ok_or_else(|| anyhow!("LLM không trả về mảng JSON"))?;
    let end = text.rfind(']').ok_or_else(|| anyhow!("LLM không trả về mảng JSON"))?;
    let arr: Vec<Value> = serde_json::from_str(&text[start..=end]).context("mảng JSON từ LLM bị lỗi")?;
    Ok(arr
        .into_iter()
        .map(|v| match v {
            Value::String(s) => s,
            other => other.to_string(),
        })
        .collect())
}

/// Dịch các đoạn còn thiếu của một chương (luồng §7.5). Lưu `translation.<lang>.json` sau mỗi lô.
/// `on_progress(done, total)` đếm theo đoạn của chương này. Cờ `cancel` được kiểm tra trước mỗi lô.
pub async fn translate_chapter(
    library: &crate::library::Library,
    book: &crate::model::Book,
    translation: &mut crate::model::Translation,
    chapter: usize,
    translator: &Translator,
    cancel: &std::sync::atomic::AtomicBool,
    on_progress: &(dyn Fn(usize, usize) + Send + Sync),
) -> Result<()> {
    use std::sync::atomic::Ordering;
    const TITLE: usize = usize::MAX;
    translation.fit_to(book);
    let ch = book.chapters.get(chapter).ok_or_else(|| anyhow::anyhow!("không có chương {chapter}"))?;
    let mut items: Vec<(usize, String)> = Vec::new();
    if translation.chapter_titles[chapter].is_none() && !ch.title.trim().is_empty() {
        items.push((TITLE, ch.title.clone()));
    }
    for (i, p) in ch.paragraphs.iter().enumerate() {
        if translation.chapters[chapter][i].is_none() {
            items.push((i, p.clone()));
        }
    }
    let total = items.len();
    let mut done = 0;
    on_progress(0, total);
    for batch in translator.make_batches(items) {
        if cancel.load(Ordering::Relaxed) {
            bail!("Đã hủy dịch (các đoạn đã dịch được giữ lại).");
        }
        let texts: Vec<String> = batch.iter().map(|(_, t)| t.clone()).collect();
        let out = translator.translate_batch(&texts).await?;
        for ((idx, _), t) in batch.iter().zip(out) {
            if *idx == TITLE {
                translation.chapter_titles[chapter] = Some(t);
            } else {
                translation.chapters[chapter][*idx] = Some(t);
            }
        }
        library.save_translation(&book.id, translation)?;
        done += batch.len();
        on_progress(done, total);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn parse_fenced() {
        let v = super::parse_json_array("```json\n[\"a\", \"b\"]\n```").unwrap();
        assert_eq!(v, vec!["a", "b"]);
    }
}
