"""画软件图标：和界面左上角那面帆一样。python tools/icon.py"""
from pathlib import Path

from PIL import Image, ImageDraw

SAIL = [
    ([(14, 2), (27, 22), (14, 22)], "#ffffff"),
    ([(12, 8), (12, 22), (3, 22)], "#ff4a29"),
    ([(2, 24), (28, 24), (23, 28), (7, 28)], "#ffdba8"),
]


def draw(size: int) -> Image.Image:
    big = size * 8
    im = Image.new("RGBA", (big, big))
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((0, 0, big - 1, big - 1), big * 0.2, fill="#141017")
    # 小尺寸留白少一点，任务栏里才看得清
    pad = 0.14 if size >= 48 else 0.08
    k = big * (1 - 2 * pad) / 30
    for pts, color in SAIL:
        d.polygon([(big * pad + x * k, big * pad + y * k) for x, y in pts], fill=color)
    return im.resize((size, size), Image.LANCZOS)


out = Path(__file__).parent.parent / "src-tauri/icons"
out.mkdir(exist_ok=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
ims = [draw(s) for s in sizes]
ims[-1].save(out / "icon.ico", sizes=[(s, s) for s in sizes], append_images=ims[:-1])
ims[-1].save(out / "icon.png")
