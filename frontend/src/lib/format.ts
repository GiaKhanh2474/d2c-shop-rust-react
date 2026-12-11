// Display formatting. Money values are integer VND; no floating-point arithmetic on money.

const vnd = new Intl.NumberFormat('vi-VN', { style: 'currency', currency: 'VND', maximumFractionDigits: 0 });
const dateTime = new Intl.DateTimeFormat('vi-VN', {
  timeZone: 'Asia/Ho_Chi_Minh',
  day: '2-digit',
  month: '2-digit',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
  hour12: false,
});
const decimal = new Intl.NumberFormat('vi-VN', { maximumFractionDigits: 1, minimumFractionDigits: 1 });
const integer = new Intl.NumberFormat('vi-VN');

/** 199000 → "199.000 ₫" */
export function formatVnd(value: number): string {
  return vnd.format(Math.trunc(value)).replace(/ /g, ' ');
}

/** ISO timestamp → "dd/MM/yyyy HH:mm" in Vietnam time. */
export function formatDateTime(iso: string): string {
  const parts = Object.fromEntries(dateTime.formatToParts(new Date(iso)).map((p) => [p.type, p.value]));
  return `${parts.day}/${parts.month}/${parts.year} ${parts.hour}:${parts.minute}`;
}

/** 4.5 → "4,5" */
export function formatRating(value: number): string {
  return decimal.format(value);
}

export function formatCount(value: number): string {
  return integer.format(value);
}

/** Remaining time as "mm:ss" (or "h giờ mm phút" when long). */
export function formatCountdown(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const seconds = total % 60;
  if (hours > 0) return `${hours} giờ ${String(minutes).padStart(2, '0')} phút`;
  return `${String(minutes).padStart(2, '0')}:${String(seconds).padStart(2, '0')}`;
}
