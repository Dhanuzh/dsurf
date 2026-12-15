// Start page background: the sky (default), the space colour, a preset
// gradient, or your own picture (scaled down and kept in this browser's
// storage; nothing is uploaded).
import { saveBg, st } from "./state.svelte";

export const BGS: Record<string, [string, string]> = {
  sky: ["Sky", ""],
  space: ["Space colour", ""],
  aurora: ["Aurora", "radial-gradient(60% 55% at 12% 0%, rgba(110, 80, 230, .75), transparent 70%), radial-gradient(50% 50% at 92% 8%, rgba(20, 170, 170, .6), transparent 70%), radial-gradient(70% 60% at 50% 105%, rgba(200, 70, 130, .45), transparent 70%), #0d0f1c"],
  dusk: ["Dusk", "linear-gradient(160deg, #2a1b3d 0%, #44318d 45%, #e98074 100%)"],
  ocean: ["Ocean", "linear-gradient(165deg, #0b2545 0%, #13315c 50%, #1b6b8f 100%)"],
  forest: ["Forest", "linear-gradient(160deg, #0f2419 0%, #1d4430 55%, #4f7942 100%)"],
  paper: ["Paper", "linear-gradient(180deg, #f6f1e7, #ece4d4)"],
};

export function pickImage(): void {
  const input = document.createElement("input");
  input.type = "file";
  input.accept = "image/*";
  input.onchange = () => {
    const f = input.files && input.files[0];
    if (!f) return;
    const im = new Image();
    im.onload = () => {
      const scale = Math.min(1, 2200 / Math.max(im.width, im.height));
      const c = document.createElement("canvas");
      c.width = Math.round(im.width * scale);
      c.height = Math.round(im.height * scale);
      c.getContext("2d")!.drawImage(im, 0, 0, c.width, c.height);
      URL.revokeObjectURL(im.src);
      saveBg({ ...st.bg, kind: "image", image: c.toDataURL("image/jpeg", 0.84) });
    };
    im.src = URL.createObjectURL(f);
  };
  input.click();
}
