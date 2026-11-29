// Gom giọng Kokoro: Mỹ/Anh × Nữ/Nam, điểm cao trước (docs/TTS-Kokoro.md §5).
const GRADE_ORDER = ['A', 'A-', 'B+', 'B', 'B-', 'C+', 'C', 'C-', 'D+', 'D', 'D-', 'F+', 'F'];
const gradeRank = (g) => { const i = GRADE_ORDER.indexOf(g); return i < 0 ? 99 : i; };

/** [{ label, voices: [{id,label}] }]: "Mỹ · Nữ", "Mỹ · Nam", "Anh · Nữ", "Anh · Nam". Nhãn kèm điểm: "Heart (A)". */
export function groupKokoro(list) {
  const keys = [['en-us', 'female', 'Mỹ · Nữ'], ['en-us', 'male', 'Mỹ · Nam'], ['en-gb', 'female', 'Anh · Nữ'], ['en-gb', 'male', 'Anh · Nam']];
  return keys.map(([lang, gender, label]) => ({
    label,
    voices: (list || []).filter((v) => v.lang === lang && v.gender === gender)
      .sort((a, b) => gradeRank(a.grade) - gradeRank(b.grade))
      .map((v) => ({ id: v.id, label: v.grade ? `${v.label} (${v.grade})` : v.label })),
  })).filter((g) => g.voices.length);
}

/** Giọng hệ thống đọc được ngôn ngữ `lang` (so sánh phần đầu: 'en' khớp 'en-US'). */
export function systemFor(list, lang) {
  return (list || []).filter((v) => String(v.lang || '').toLowerCase().split(/[-_]/)[0] === lang);
}

// Gom giọng VieNeu theo vùng miền để hiện trong danh sách chọn.
// Nhãn từ sidecar có dạng "⭐ Hải Đăng — Nam · Bắc · Phong cách tự nhiên" (giới tính · vùng · phong cách).

const REGION_RE = /—\s*(?:Nam|Nữ)\s*·\s*(Bắc|Nam|Trung)\b/;

/** Nhãn gọn để hiển thị: bỏ ⭐ đầu dòng. */
export function cleanLabel(label) {
  return String(label || '').replace(/^[^\p{L}\p{N}]+/u, '').trim();
}

/** [{ label, voices: [{id,label}] }] theo thứ tự: giọng của bạn, Bắc, Nam, Trung, Khác. */
export function groupVoices(list) {
  const order = ['Giọng của bạn', 'Giọng Bắc', 'Giọng Nam', 'Giọng Trung', 'Khác'];
  const groups = new Map(order.map((k) => [k, []]));
  for (const v of list || []) {
    let key = 'Khác';
    if (v.custom) key = 'Giọng của bạn';
    else {
      const m = REGION_RE.exec(v.label || '');
      if (m) key = `Giọng ${m[1]}`;
    }
    groups.get(key).push({ id: v.id, label: cleanLabel(v.label) });
  }
  return order.map((k) => ({ label: k, voices: groups.get(k) })).filter((g) => g.voices.length);
}
