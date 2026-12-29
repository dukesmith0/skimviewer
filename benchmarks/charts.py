"""Draws the graphs of the README (`viewers`) and of the one of skimviewer-ai (`ai`) from the results, each once for light and once for dark pages. No number is typed in here.

    python benchmarks/charts.py viewers RESULTS.json OUT_FOLDER       what viewers.py has written
    python benchmarks/charts.py ai OUT_FOLDER TOKENS.json RUN.json...  what learn.py and questions.py in skimviewer-ai have written

One bar for each program, in panels with a scale of their own, because a small part takes a hundredth of what a large
assembly takes. For the AI, right answers are plotted against seconds and against tokens, because one is worth little without the other. SkimViewer is blue, all others
are gray, and everything has its number.
"""
import json, math, statistics, sys
from html import escape
from pathlib import Path

INK = {"light": {"page": "#ffffff", "text": "#191919", "quiet": "#666666", "line": "#c2c2c2", "ours": "#257de0", "others": "#a6a6a6"},
       "dark": {"page": "#191919", "text": "#efefef", "quiet": "#9c9c9c", "line": "#474747", "ours": "#338ced", "others": "#707070"}}
WIDTH, NAMES, ROW, BAR, NUMBERS = 760, 210, 24, 14, 120

FILES = {"features.step": "STEP, one part, 0.1 MB", "as1-oc-214.stp": "STEP, assembly of 18 parts, 0.4 MB", "bodies_1000_unique.step": "STEP, assembly of 1,000 different parts, 24 MB",
         "3dbenchy.stl": "STL, 226,000 triangles", "nasa_moon_tycho.stl": "STL, 950,000 triangles"}
PROGRAMS = {"first": "SkimViewer, first time", "again": "SkimViewer, opened before", "f3d": "F3D 4.0.1", "foxtrot": "Foxtrot", "papa": "Papa's Best STL Viewer"}
WAYS = {"skimviewer": "AI with SkimViewer", "alone": "AI alone", "picture": "AI with a picture"}


def seconds(v):
    return f"{v:.2f} s" if v < 10 else f"{v:,.0f} s"


def page(out, name, title, below, height, inside):
    """`inside` gets the colors and a function for texts, and returns what comes under the title."""
    for mode, ink in INK.items():
        text = lambda x, y, words, size=12, color="text", bold=False: f'<text x="{x}" y="{y}" font-size="{size}" fill="{ink[color]}"{" font-weight=" + chr(34) + "600" + chr(34) if bold else ""}>{escape(words)}</text>'
        parts = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" viewBox="0 0 {WIDTH} {height}" font-family="system-ui, -apple-system, \'Segoe UI\', sans-serif" role="img">',
                 f"<title>{escape(title)}</title>", f'<rect width="{WIDTH}" height="{height}" rx="8" fill="{ink["page"]}"/>', text(16, 28, title, 16, bold=True), text(16, 48, below, 12, "quiet")]
        (Path(out) / f"{name}-{mode}.svg").write_text("\n".join([*parts, *inside(ink, text), "</svg>"]) + "\n", "utf-8")


def draw(out, name, title, below, panels):
    """Bars. `panels` is a list of a heading and rows: name, value or None, the number as text or why there is none, and whether it is
    ours. The longest bar fills its panel."""
    def inside(ink, text):
        parts, y = [], 64
        for heading, rows in panels:
            most = max((v for _, v, _, _ in rows if v is not None), default=0) or 1
            parts.append(text(16, y + 19, heading, 12, bold=True))
            y += 30
            parts.append(f'<path d="M{NAMES} {y}V{y + ROW * len(rows) - 4}" stroke="{ink["line"]}" stroke-width="1"/>')
            for label, value, number, ours in rows:
                long = (WIDTH - NAMES - NUMBERS) * (value or 0) / most
                parts.append(text(16, y + 14, label, 12, "text" if ours else "quiet"))
                if value:
                    long = max(long, 1.5)
                    r = min(4, long)
                    parts.append(f'<path d="M{NAMES} {y + 3}h{long - r:.1f}a{r:.1f} {r:.1f} 0 0 1 {r:.1f} {r:.1f}v{BAR - 2 * r:.1f}a{r:.1f} {r:.1f} 0 0 1 -{r:.1f} {r:.1f}h-{long - r:.1f}z" fill="{ink["ours" if ours else "others"]}"/>')
                parts.append(text(round(NAMES + long + 7, 1), y + 14, number, 12, "text" if value is not None else "quiet", ours and value is not None))
                y += ROW
        return parts

    page(out, name, title, below, 64 + sum(30 + ROW * len(rows) for _, rows in panels) + 6, inside)


def plot(out, name, title, below, across, step, up, most, dots):
    """A dot for each of `dots`: name, what it took, right answers, the numbers as text, and whether it is ours. There is a number
    below at every `step`, and `most` answers can be right."""
    left, right, top, bottom = 48, WIDTH - 24, 96, 356
    end = step * math.ceil(max(x for _, x, _, _, _ in dots) * 1.2 / step)
    at = lambda x, y: (round(left + (right - left) * x / end, 1), round(bottom - (bottom - top) * y / most, 1))

    def inside(ink, text):
        parts = [text(16, 80, up, 12, bold=True), text(left, bottom + 44, across, 12, bold=True)]
        for value in range(0, most + 1, 10):
            y = at(0, value)[1]
            parts += [f'<path d="M{left} {y}H{right}" stroke="{ink["line"]}" stroke-width="{1 if value == 0 else 0.5}"/>', text(16, y + 4, str(value), 12, "quiet")]
        parts += [text(round(at(value, 0)[0] - 3.3 * len(f"{value:,}"), 1), bottom + 20, f"{value:,}", 12, "quiet") for value in range(0, end + 1, step)]
        for label, x, y, numbers, ours in dots:
            x, y = at(x, y)
            parts += [f'<circle cx="{x}" cy="{y}" r="7" fill="{ink["ours" if ours else "others"]}"/>', text(x + 14, y + 4, f"{label}: {numbers}", 12, "text", ours)]
        return parts

    page(out, name, title, below, bottom + 60, inside)


def viewers(results, out):
    report = json.loads(Path(results).read_text("utf-8"))

    def chart(name, title, below, key, number, scale=1.):
        panels = []
        for file, heading in FILES.items():
            rows = []
            for program, label in PROGRAMS.items():
                if row := report[file].get(program):
                    value = row.get(key)
                    value = value[0] if isinstance(value, list) else value
                    rows.append((label, None, "does not open it", False) if value is None else (label, value * scale, number(value * scale), program in ("first", "again")))
            panels.append((heading, rows))
        draw(out, name, title, below, panels)

    runs = max(row["runs"] for programs in report.values() for row in programs.values())
    chart("time", "How long until the model is on screen", f"Seconds from starting the program to the finished picture. Median of {runs} runs, shorter is better", "finished_ms", seconds, 1e-3)
    chart("memory", "Memory with the model open", "MB in use by the program and all that it starts, once the picture is finished. Less is better", "then_mb", lambda v: f"{v:,.0f} MB")
    chart("processor", "Processor time to open the model", "Seconds of work on all cores together. Less is better", "open_cpu_s", seconds)


def ai(out, tokens, runs):
    runs = [json.loads(Path(run).read_text("utf-8")) for run in runs]
    rows = [row for run in runs for row in run["sessions"] if "error" not in row]
    (model, effort), = {(run["model"], run["effort"]) for run in runs}  # one, or the plot would mix two
    maker, family, *number = model.split("-")
    questions = {row["question"] for row in rows}
    of = {way: some for way in WAYS if (some := [row for row in rows if row["way"] == way])}
    each = max(len(some) for some in of.values()) // len(questions)
    most = max(len(some) for some in of.values())
    below = f"{maker.title()} {family.title()} {'.'.join(number)} at {effort} effort, {len(questions)} questions about CAD files, {each} times each. The closer to the top left, the better"

    def against(name, title, across, step, took, number):
        dots = []
        for way in of:
            right, middle = sum(row["right"] for row in of[way]), statistics.median(map(took, of[way]))
            dots.append((WAYS[way], middle, right, f"{right} of {len(of[way])}, {number(middle)}", way == "skimviewer"))
        plot(out, name, title, below, across, step, f"Right answers, of {most}", most, dots)

    against("right", "How many answers are right, and how fast they come", "Seconds until the answer, median", 5, lambda row: row["seconds"], lambda v: f"{v:.{0 if v >= 10 else 1}f} s")
    against("tokens", "How many answers are right, and how many tokens they take", "Tokens for one answer, read and written together, median", 25_000, lambda row: row["tokens_read"] + row["tokens_written"], lambda v: f"{v:,.0f}")
    learn = json.loads(Path(tokens).read_text("utf-8"))
    draw(out, "learn", "Reading the whole file, or SkimViewer's summary of it", "Tokens, counted with o200k_base, an estimate for Claude. The summary has sizes, parts, faces and volume, not every detail",
         [(row["what"], [("SkimViewer's summary", row["summary"], f"{row['summary']:,}", True), ("The file itself", row["file"], f"{row['file']:,}", False)]) for row in learn])


if __name__ == "__main__":
    what, *rest = sys.argv[1:]
    if what == "viewers":
        viewers(*rest)
    else:
        ai(rest[0], rest[1], rest[2:])
