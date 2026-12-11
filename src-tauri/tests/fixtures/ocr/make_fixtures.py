"""Draws the synthetic pictures the Windows OCR diagnostic reads (src-tauri/src/ocr.rs).

Run from anywhere with `python3 -I make_fixtures.py`; it writes the PNGs next to itself. Each
picture also gets a `@2x` copy enlarged from the 1x pixels (bicubic), like a browser canvas
scaling a small picture up before it is read. Free fonts only: Liberation, DejaVu, Noto CJK.
"""
import os

from PIL import Image, ImageDraw, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
LIB = "/usr/share/fonts/truetype/liberation/"
NOTO = "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc"
WIDTH = 700
MARGIN = 20


def serif(size, italic=False):
    return ImageFont.truetype(LIB + ("LiberationSerif-Italic.ttf" if italic else "LiberationSerif-Regular.ttf"), size)


def sans(size):
    return ImageFont.truetype(LIB + "LiberationSans-Regular.ttf", size)


def cjk(size):
    return ImageFont.truetype(NOTO, size, index=2)  # Noto Sans CJK SC


def wrap(draw, text, font, width):
    """Greedy word wrap (spaces between words; Chinese wraps per character)."""
    units = list(text) if " " not in text else text.split(" ")
    sep = "" if " " not in text else " "
    lines, cur = [], ""
    for u in units:
        trial = cur + sep + u if cur else u
        if draw.textlength(trial, font=font) <= width:
            cur = trial
        else:
            lines.append(cur)
            cur = u
    if cur:
        lines.append(cur)
    return lines


def paragraph(draw, y, text, font, leading=1.3, x=MARGIN, width=WIDTH - 2 * MARGIN):
    for line in wrap(draw, text, font, width):
        draw.text((x, y), line, font=font, fill="black")
        y += round(font.size * leading)
    return y


def save(name, img):
    img.save(os.path.join(HERE, name + ".png"))
    big = img.resize((img.width * 2, img.height * 2), Image.BICUBIC)
    big.save(os.path.join(HERE, name + "@2x.png"))


def canvas(h):
    img = Image.new("RGB", (WIDTH, h), "white")
    return img, ImageDraw.Draw(img)


CAPTIONS = [
    "a. Rx populated with empty buffers. Three packets arrive.",
    "b. NIC stores the incoming packets in Rx at the head, updating the head and the CR accordingly.",
    "c. CPU re-arms the Rx ring with fresh buffers and processes the packets, notifying the NIC about the updated Rx tail.",
]
FIGURE = ("Figure 1: PrivRing packet reception using a single private receive ring and associated "
          "completion ring. For simplicity, we depict only the Rx ring's head and tail positions.")


def italic_captions(size, name):
    img, d = canvas(40 + 6 * round(size * 1.3) + 3 * size)
    y = MARGIN
    for c in CAPTIONS:
        y = paragraph(d, y, c, serif(size, italic=True)) + size
    save(name, img.crop((0, 0, WIDTH, y + MARGIN - size)))


def upright_caption():
    img, d = canvas(200)
    y = paragraph(d, MARGIN, FIGURE, serif(20))
    save("upright_caption", img.crop((0, 0, WIDTH, y + MARGIN)))


def chinese():
    img, d = canvas(200)
    text = "网卡把收到的数据包存入接收环的头部，并相应地更新头指针和完成环。处理器随后用新的缓冲区重新填充接收环。"
    y = paragraph(d, MARGIN, text, cjk(20), leading=1.5)
    save("chinese", img.crop((0, 0, WIDTH, y + MARGIN)))


def mixed():
    img, d = canvas(260)
    y = paragraph(d, MARGIN, "The receive ring holds the buffers the NIC fills with incoming packets.", serif(20))
    y = paragraph(d, y + 10, "打开 README 文件查看接收环的说明。", cjk(20), leading=1.5)
    y = paragraph(d, y + 10, "The CPU then hands fresh buffers back to the ring.", serif(20))
    img = img.crop((0, 0, WIDTH, y + MARGIN))
    save("mixed", img)
    # The same picture photographed slightly askew.
    for degrees in (3, 8):
        save(f"mixed_tilt{degrees}", img.rotate(degrees, resample=Image.BICUBIC, expand=True, fillcolor="white"))


def labels():
    size = 20
    img, d = canvas(330)
    # A row of buffer slots with subscripted labels under an italic caption line.
    y = paragraph(d, MARGIN, CAPTIONS[1].split(", ")[0] + ",", serif(size, italic=True))
    y += 4
    big, small = serif(size, italic=True), serif(round(size * 0.7), italic=True)
    x = 60
    for i in range(8):
        d.text((x, y), "b", font=big, fill="black")
        d.text((x + d.textlength("b", font=big), y + round(size * 0.45)), str(i), font=small, fill="black")
        x += 75
    y += 2 * size
    # Boxes and labels like a diagram.
    for i in range(8):
        d.rectangle((50 + 75 * i, y, 50 + 75 * i + 60, y + 30), outline="black", width=2)
    y += 50
    d.text((70, y), "NIC", font=sans(size), fill="black")
    d.rectangle((60, y - 6, 120, y + 30), outline="black", width=2)
    d.text((220, y), "core", font=serif(size), fill="black")
    d.text((370, y), "Rx", font=serif(size, italic=True), fill="black")
    d.text((520, y), "CR", font=serif(size, italic=True), fill="black")
    y += 60
    d.text((120, y), "tail", font=serif(size, italic=True), fill="black")
    d.polygon([(100, y + 4), (100, y + 20), (112, y + 12)], fill="black")  # an arrow before "tail"
    d.text((420, y), "head", font=serif(size, italic=True), fill="black")
    d.polygon([(400, y + 4), (400, y + 20), (412, y + 12)], fill="black")
    save("labels", img.crop((0, 0, WIDTH, y + size + MARGIN)))


def label_row(name, spacing, subscript):
    """Caption b's last line with a row of buffer labels right under it, as in a figure."""
    size = 20
    img, d = canvas(120)
    y = paragraph(d, MARGIN, "CR accordingly.", serif(size, italic=True)) + 2
    big, small = serif(size, italic=True), serif(round(size * 0.7), italic=True)
    x = 40
    for i in range(8):
        if subscript:
            d.text((x, y), "b", font=big, fill="black")
            d.text((x + d.textlength("b", font=big), y + round(size * 0.45)), str(i), font=small, fill="black")
        else:
            d.text((x, y), f"b{i}", font=big, fill="black")
        x += spacing
    save(name, img.crop((0, 0, WIDTH, y + size + MARGIN)))


MIXED_LINES = [
    "请阅读 README.md",
    "安装 Python 3.12",
    "在 src-tauri/src/ocr.rs 中修改 merge_passes 函数",
    "使用 Windows OCR 识别 English text",
]


def mixed_lines():
    """Chinese lines with Latin words in them, all in the Chinese font."""
    img, d = canvas(260)
    y = MARGIN
    for line in MIXED_LINES:
        d.text((MARGIN, y), line, font=cjk(20), fill="black")
        y += 40
    save("mixed_lines", img.crop((0, 0, WIDTH, y + MARGIN - 10)))


def short_chinese():
    """One-character Chinese labels: Yes/No buttons, figure and table marks, a count."""
    img, d = canvas(220)
    d.text((MARGIN, MARGIN), "Delete the selected file?", font=sans(20), fill="black")
    for x, text in ((60, "是"), (200, "否")):
        d.rectangle((x - 20, 70, x + 40, 106), outline="black", width=2)
        d.text((x, 76), text, font=cjk(20), fill="black")
    d.text((60, 150), "图", font=cjk(20), fill="black")
    d.text((300, 150), "表", font=cjk(20), fill="black")
    d.text((520, 150), "5个", font=cjk(20), fill="black")
    save("short_chinese", img.crop((0, 0, WIDTH, 200)))


if __name__ == "__main__":
    italic_captions(20, "italic_captions")
    italic_captions(14, "italic_captions_small")
    upright_caption()
    chinese()
    mixed()
    labels()
    label_row("label_row", 80, subscript=False)
    label_row("label_row_sub", 45, subscript=True)
    mixed_lines()
    short_chinese()
