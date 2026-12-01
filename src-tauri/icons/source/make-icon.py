# Draws icon.png (1024 px). Then: pnpm tauri icon src-tauri/icons/source/icon.png
# To use your own artwork instead, replace icon.png and run that command.
from PIL import Image, ImageDraw
S = 4  # supersample
N = 1024 * S
img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
m = 100 * S                     # macOS-style margin around the tile
d.rounded_rectangle([m, m, N - m, N - m], radius=185 * S, fill=(47, 106, 208, 255))
w = (255, 255, 255, 255)
# A geometric "F": stem, top arm, shorter middle arm, with rounded ends.
x0, y0 = 340 * S, 262 * S
t = 118 * S                     # stroke thickness
r = 22 * S
d.rounded_rectangle([x0, y0, x0 + t, 762 * S], radius=r, fill=w)
d.rounded_rectangle([x0, y0, 700 * S, y0 + t], radius=r, fill=w)
d.rounded_rectangle([x0, 460 * S, 620 * S, 460 * S + t], radius=r, fill=w)
img.resize((1024, 1024), Image.LANCZOS).save(__import__("os").path.join(__import__("os").path.dirname(__file__), "icon.png"))
