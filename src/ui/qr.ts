import { encode } from "uqr";

/** Generates a crisp single-path SVG QR code for any URL or pairing string. */
export function renderQrCodeSvg(
  text: string,
  size = 76,
  className = "rg-qr-svg",
): string {
  const payload = text.trim() || "https://antigravity.google.com";
  const qr = encode(payload, { ecc: "M", border: 2 });
  const dim = qr.size;
  let d = "";
  for (let y = 0; y < dim; y += 1) {
    const row = qr.data[y];
    let runStart = -1;
    for (let x = 0; x <= dim; x += 1) {
      const on = x < dim && Boolean(row[x]);
      if (on && runStart < 0) {
        runStart = x;
      } else if (!on && runStart >= 0) {
        d += `M${runStart},${y}h${x - runStart}v1h-${x - runStart}z`;
        runStart = -1;
      }
    }
  }
  return `<svg class="${className}" width="${size}" height="${size}" viewBox="0 0 ${dim} ${dim}" shape-rendering="crispEdges" aria-hidden="true"><rect width="${dim}" height="${dim}" fill="#ffffff"/><path fill="#0b0c0f" d="${d}"/></svg>`;
}
