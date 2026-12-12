// The same rules as security::check_url on the Rust side. The window uses them to show what a
// link really is before asking; Rust checks again before anything opens.

export type UrlCheck = { ok: true; url: string; scheme: "http" | "https" | "mailto"; host: string } | { ok: false; reason: string };

export function checkUrl(url: string): UrlCheck {
  const u = url.trim();
  if (!u || u.length > 4096) return { ok: false, reason: "That link has no usable address." };
  // Plain ASCII only: hidden direction marks, look-alike letters, spaces and control characters are refused.
  if (!/^[\x21-\x7e]+$/.test(u)) return { ok: false, reason: "That link contains hidden or unusual characters, so TekPDF will not open it." };
  const lower = u.toLowerCase();
  const web = /^https?:\/\/[^/]/.test(lower);
  if (web) {
    const rest = u.slice(u.indexOf("://") + 3);
    const host = rest.split(/[/?#]/)[0].replace(/^[^@]*@/, "");
    return { ok: true, url: u, scheme: lower.startsWith("https") ? "https" : "http", host };
  }
  if (lower.startsWith("mailto:") && u.length > 7) return { ok: true, url: u, scheme: "mailto", host: u.slice(7).split("?")[0] };
  const scheme = u.split(":")[0];
  return { ok: false, reason: 'TekPDF only opens web (http, https) and email (mailto) links. This one uses "' + scheme + ':" and was blocked.' };
}

/** Plain words for an action TekPDF refused to run. */
export function blockedWords(action: string): string {
  const a = action.toLowerCase();
  if (a.includes("javascript")) return "a script (JavaScript)";
  if (a.includes("launch")) return "a program launch";
  if (a.includes("submitform")) return "sending form data to the internet";
  if (a.includes("gotor") || a.includes("gotoe")) return "opening another file";
  if (a.includes("importdata")) return "importing outside data";
  if (a.includes("uri")) return "a link with an unsafe address";
  return "an unsafe action (" + action + ")";
}
