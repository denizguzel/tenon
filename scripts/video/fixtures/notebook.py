"""Writes the Jupyter notebook of the `lighthouse` demo repository. Version 2 adds a
release to the table and redraws the chart, so the notebook preview has text, output and
picture changes.

    python notebook.py OUT.ipynb 1|2
"""
import base64
import io
import json
import sys

from PIL import Image, ImageDraw, ImageFont

out, version = sys.argv[1], int(sys.argv[2])
releases = [("0.1", 41), ("0.2", 33), ("0.3", 26), ("0.4", 19)]
if version == 2:
    releases.append(("0.5", 12))


def chart():
    w, h = 640, 300
    im = Image.new("RGB", (w, h), (255, 255, 255))
    d = ImageDraw.Draw(im)
    try:
        font = ImageFont.truetype("DejaVuSans.ttf", 14)
    except OSError:
        font = ImageFont.load_default()
    d.line((50, 20, 50, 260), fill=(90, 90, 90))
    d.line((50, 260, 620, 260), fill=(90, 90, 90))
    step = 540 / 5
    for i, (name, ms) in enumerate(releases):
        x = 70 + i * step
        top = 260 - ms * 5
        d.rectangle((x, top, x + step * 0.6, 260), fill=(20, 135, 122))
        d.text((x + step * 0.3, 270), name, fill=(60, 60, 60), font=font, anchor="mt")
        d.text((x + step * 0.3, top - 6), f"{ms} ms", fill=(60, 60, 60), font=font, anchor="mb")
    buf = io.BytesIO()
    im.save(buf, "PNG", optimize=True)
    return base64.b64encode(buf.getvalue()).decode()


table = "\n".join(f"{name:>7}  {ms:>4} ms" for name, ms in releases)
cells = [
    {"cell_type": "markdown", "metadata": {}, "source": [
        "# Startup time by release\n", "\n",
        "Median of 20 cold starts on the same machine.",
    ]},
    {"cell_type": "code", "execution_count": 1, "metadata": {}, "source": [
        "import pandas as pd\n",
        "runs = pd.read_csv(\"startup.csv\")\n",
        "runs.groupby(\"release\").ms.median()",
    ], "outputs": [{"output_type": "execute_result", "execution_count": 1, "metadata": {},
                    "data": {"text/plain": ["release       ms\n", table]}}]},
    {"cell_type": "code", "execution_count": 2, "metadata": {}, "source": [
        "runs.groupby(\"release\").ms.median().plot.bar(color=\"#14877a\")",
    ], "outputs": [{"output_type": "display_data", "metadata": {},
                    "data": {"image/png": chart(), "text/plain": ["<Figure>"]}}]},
]
notebook = {"cells": cells, "metadata": {"kernelspec": {"name": "python3", "display_name": "Python 3"},
                                         "language_info": {"name": "python"}},
            "nbformat": 4, "nbformat_minor": 5}
with open(out, "w") as f:
    json.dump(notebook, f, indent=1)
    f.write("\n")
