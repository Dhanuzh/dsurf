// Things dragged onto the sidebar from a page or from Explorer.
export function droppedUrl(dt: DataTransfer): string {
  const list = (dt.getData("text/uri-list") || "").split(/\r?\n/).find((l) => l && !l.startsWith("#"));
  const u = (list || dt.getData("text/plain") || "").trim();
  return /^https?:\/\/\S+$/i.test(u) ? u : "";
}
export function droppedTitle(dt: DataTransfer): string {
  const html = dt.getData("text/html") || "";
  const m = /<a[^>]*>([\s\S]*?)<\/a>/i.exec(html);
  return m ? m[1].replace(/<[^>]+>/g, "").trim().slice(0, 200) : "";
}
export function droppedImage(dt: DataTransfer, url: string): string {
  const html = dt.getData("text/html") || "";
  const img = /<img[^>]+src="([^"]+)"/i.exec(html);
  if (img && /^https?:/i.test(img[1]) && !/<a[\s>]/i.test(html)) return img[1];
  return /\.(png|jpe?g|gif|webp|avif|svg|bmp)(\?|#|$)/i.test(url) ? url : "";
}
export const outside = (dt: DataTransfer): boolean => !dt.types.includes("text/dsurf-tab") &&
  (dt.types.includes("Files") || dt.types.includes("text/uri-list"));
