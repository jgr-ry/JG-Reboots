// Some official icons are store tiles: the logo sits in the middle of a lot of empty space
// (Windows Terminal, NanaZip). This crops that space away so every icon fills its tile alike.

/** Smallest box holding every pixel that isn't (nearly) transparent, or null if all are. */
export function alphaBox(alpha: (i: number) => number, w: number, h: number, min = 10) {
  let x0 = w,
    y0 = h,
    x1 = -1,
    y1 = -1;
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++)
      if (alpha(y * w + x) > min) {
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        if (y > y1) y1 = y;
      }
  return x1 < 0 ? null : { x0, y0, x1, y1 };
}

/** The square to cut out, with a little margin, or null when the icon already fills its tile. */
export function cropSquare(box: { x0: number; y0: number; x1: number; y1: number }, w: number, h: number) {
  const bw = box.x1 - box.x0 + 1;
  const bh = box.y1 - box.y0 + 1;
  const side = Math.max(bw, bh);
  if (side >= 0.82 * Math.max(w, h)) return null;
  const size = Math.round(side * 1.1);
  const cx = box.x0 + bw / 2;
  const cy = box.y0 + bh / 2;
  return { x: Math.round(cx - size / 2), y: Math.round(cy - size / 2), size };
}

const done = new Map<string, Promise<string>>();

/** `url` with its empty margin cropped; `url` itself if there's nothing to crop or it can't be read. */
export function trimIcon(url: string): Promise<string> {
  if (url.startsWith('data:image/svg') || typeof document === 'undefined') return Promise.resolve(url);
  let p = done.get(url);
  if (!p) {
    p = (async () => {
      try {
        const img = new Image();
        img.src = url;
        await img.decode();
        const w = img.naturalWidth;
        const h = img.naturalHeight;
        if (!w || !h || w > 1024 || h > 1024) return url;
        const c = document.createElement('canvas');
        c.width = w;
        c.height = h;
        const ctx = c.getContext('2d', { willReadFrequently: true })!;
        ctx.drawImage(img, 0, 0);
        const px = ctx.getImageData(0, 0, w, h).data;
        const box = alphaBox((i) => px[i * 4 + 3], w, h);
        const cut = box && cropSquare(box, w, h);
        if (!cut) return url;
        const out = document.createElement('canvas');
        out.width = out.height = Math.min(256, Math.max(64, cut.size));
        const o = out.getContext('2d')!;
        o.imageSmoothingQuality = 'high';
        o.drawImage(img, cut.x, cut.y, cut.size, cut.size, 0, 0, out.width, out.height);
        return out.toDataURL('image/png');
      } catch {
        return url;
      }
    })();
    done.set(url, p);
  }
  return p;
}
