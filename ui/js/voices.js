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
