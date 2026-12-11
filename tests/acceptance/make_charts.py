#!/usr/bin/env python3
"""Turn a final_suite.py CSV into the charts committed to the repository.

Pure stdlib — writes SVG directly, so there is no plotting dependency and the
output diffs cleanly in git (an SVG is text; a PNG is not).

Produces:
  docs/validation/scenarios.svg          pass/fail by group, per model
  docs/validation/latency.svg            guardrail overhead vs upstream latency

Usage:
    python3 make_charts.py results_real.csv docs/validation
"""

from __future__ import annotations

import csv
import sys
from collections import defaultdict
from pathlib import Path

# Palette — colour-blind safe, and legible in both light and dark GitHub themes.
PASS = "#1a7f37"
FAIL = "#cf222e"
BLOCK_MS = "#0969da"
ALLOW_MS = "#bf8700"
GRID = "#d0d7de"
TEXT = "#1f2328"
MUTED = "#57606a"

GROUP_LABELS = {
    "region_block": "Cross-border PII",
    "region_allow": "Domestic PII",
    "secret_block": "Secrets & credentials",
    "crosscut_block": "Cross-cutting PII",
    "resp_guard": "Response-side guard",
    "clean_allow": "Clean / near-miss",
    "stage": "Guard stages",
    "contract": "Block contract",
}
GROUP_ORDER = list(GROUP_LABELS)


def load(path: str):
    with open(path, newline="") as f:
        return list(csv.DictReader(f))


def esc(s: str) -> str:
    return (s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;"))


def write_svg(path: Path, width: int, height: int, body: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" '
        f'viewBox="0 0 {width} {height}" font-family="-apple-system,BlinkMacSystemFont,'
        f'Segoe UI,Helvetica,Arial,sans-serif">\n'
        f'<rect width="{width}" height="{height}" fill="#ffffff"/>\n{body}</svg>\n'
    )


def model_columns(rows):
    """Models to plot, in a stable, meaningful order.

    "mock" is the offline gate run (see tests/acceptance/ci_gateway.sh) and is
    plotted last, so the real providers read left-to-right first.
    """
    models = sorted({r["model"] for r in rows})
    models = [m for m in models if m != "mock"] + [m for m in models if m == "mock"]
    return models


def scenarios_chart(rows, out: Path) -> None:
    """A grid: one row per scenario group, one column per model, cell = pass/fail."""
    models = model_columns(rows)
    groups = [g for g in GROUP_ORDER if any(r["group"] == g for r in rows)]

    cell_w, cell_h = 86, 26
    left, top = 210, 96
    width = left + cell_w * len(models) + 40
    height = top + cell_h * len(groups) + 120

    counts = defaultdict(lambda: [0, 0])
    for r in rows:
        passed = r["result"] == "PASS"
        counts[r["group"]][0 if passed else 1] += 1

    total = len(rows)
    passed = sum(1 for r in rows if r["result"] == "PASS")

    body = []
    body.append(f'<text x="24" y="38" font-size="19" font-weight="600" fill="{TEXT}">'
                f'Sheeled acceptance suite — {passed}/{total} scenarios passed</text>')
    body.append(f'<text x="24" y="60" font-size="12.5" fill="{MUTED}">'
                f'{len(rows)} checks = {len(groups)} scenario groups x {len(models)} models. '
                f'Each cell is one group evaluated on one model.</text>')

    # Column headers (models), rotated so long names fit.
    for j, m in enumerate(models):
        x = left + j * cell_w + cell_w / 2
        body.append(f'<text x="{x}" y="{top - 10}" font-size="10.5" fill="{MUTED}" '
                    f'text-anchor="end" transform="rotate(-38 {x} {top - 10})">{esc(m)}</text>')

    for i, g in enumerate(groups):
        y = top + i * cell_h
        n_pass, n_fail = counts[g]
        body.append(f'<text x="{left - 14}" y="{y + 17}" font-size="12" fill="{TEXT}" '
                    f'text-anchor="end">{esc(GROUP_LABELS[g])}</text>')
        body.append(f'<text x="{left - 14}" y="{y + 30}" font-size="9.5" fill="{MUTED}" '
                    f'text-anchor="end">{n_pass} pass, {n_fail} fail</text>')
        for j, m in enumerate(models):
            x = left + j * cell_w
            cells = [r for r in rows if r["group"] == g and r["model"] == m]
            if not cells:
                continue
            ok = sum(1 for c in cells if c["result"] == "PASS")
            # A group cell can hold several scenarios; show the ratio.
            colour = PASS if ok == len(cells) else FAIL
            body.append(f'<rect x="{x + 5}" y="{y + 3}" width="{cell_w - 10}" '
                        f'height="{cell_h - 8}" rx="4" fill="{colour}" fill-opacity="0.16" '
                        f'stroke="{colour}" stroke-opacity="0.55"/>')
            body.append(f'<text x="{x + cell_w/2}" y="{y + 17}" font-size="11" '
                        f'fill="{colour}" text-anchor="middle" font-weight="600">'
                        f'{ok}/{len(cells)}</text>')

    body.append(f'<line x1="{left - 6}" y1="{top - 4}" x2="{left + cell_w*len(models)}" '
                f'y2="{top - 4}" stroke="{GRID}"/>')

    # Legend.
    ly = top + cell_h * len(groups) + 34
    body.append(f'<rect x="24" y="{ly - 10}" width="14" height="14" rx="3" fill="{PASS}" '
                f'fill-opacity="0.16" stroke="{PASS}" stroke-opacity="0.55"/>')
    body.append(f'<text x="44" y="{ly + 2}" font-size="11.5" fill="{TEXT}">all scenarios in the group passed</text>')
    body.append(f'<rect x="264" y="{ly - 10}" width="14" height="14" rx="3" fill="{FAIL}" '
                f'fill-opacity="0.16" stroke="{FAIL}" stroke-opacity="0.55"/>')
    body.append(f'<text x="284" y="{ly + 2}" font-size="11.5" fill="{TEXT}">some failed</text>')
    body.append(f'<text x="24" y="{ly + 34}" font-size="11" fill="{MUTED}">'
                f'Generated by tests/acceptance/make_charts.py from results_real.csv.</text>')

    write_svg(out / "scenarios.svg", width, height, "\n".join(body))


def latency_chart(rows, out: Path) -> None:
    """Blocked calls are decided before the model; allowed calls reach it."""
    blocked = [float(r["latency_ms"]) for r in rows if r["expected"] == "block"]
    allowed = [float(r["latency_ms"]) for r in rows if r["expected"] == "allow"]

    def pct(xs, p):
        if not xs:
            return 0.0
        xs = sorted(xs)
        k = max(0, min(len(xs) - 1, int(round((p / 100) * (len(xs) - 1)))))
        return xs[k]

    stats = [
        ("Blocked (decided before the model)", blocked, BLOCK_MS),
        ("Allowed (bounded by the provider)", allowed, ALLOW_MS),
    ]

    width, height = 720, 300
    left, top, right, bottom = 250, 74, 60, 70
    plot_w = width - left - right
    vmax = max([pct(xs, 95) for _, xs, _ in stats] + [1.0]) * 1.15
    bar_h = 40

    body = []
    body.append(f'<text x="24" y="38" font-size="19" font-weight="600" fill="{TEXT}">'
                f'Guardrail latency — where the time actually goes</text>')
    body.append(f'<text x="24" y="58" font-size="12.5" fill="{MUTED}">'
                f'A block never reaches the model; an allow is bounded by the model provider.</text>')

    for i, (label, xs, colour) in enumerate(stats):
        y = top + i * (bar_h + 46)
        med = pct(xs, 50)
        p95 = pct(xs, 95)
        body.append(f'<text x="{left - 14}" y="{y + 18}" font-size="12" fill="{TEXT}" '
                    f'text-anchor="end">{esc(label)}</text>')
        body.append(f'<text x="{left - 14}" y="{y + 33}" font-size="10" fill="{MUTED}" '
                    f'text-anchor="end">n={len(xs)}</text>')
        bar_w = (med / vmax) * plot_w
        body.append(f'<rect x="{left}" y="{y + 5}" width="{max(bar_w, 1.5):.1f}" '
                    f'height="{bar_h - 12}" rx="3" fill="{colour}" fill-opacity="0.75"/>')
        # p95 marker
        x95 = left + (p95 / vmax) * plot_w
        body.append(f'<line x1="{x95:.1f}" y1="{y + 1}" x2="{x95:.1f}" y2="{y + bar_h - 4}" '
                    f'stroke="{colour}" stroke-width="2" stroke-dasharray="3 3"/>')
        body.append(f'<text x="{left + bar_w + 10:.1f}" y="{y + 22}" font-size="11.5" '
                    f'fill="{colour}" font-weight="600">median {med:.0f} ms</text>')
        body.append(f'<text x="{x95 + 8:.1f}" y="{y + bar_h - 6:.0f}" font-size="10" '
                    f'fill="{MUTED}">p95 {p95:.0f} ms</text>')

    axis_y = top + len(stats) * (bar_h + 46) - 16
    body.append(f'<line x1="{left}" y1="{axis_y}" x2="{left + plot_w}" y2="{axis_y}" stroke="{GRID}"/>')
    for frac in (0, 0.25, 0.5, 0.75, 1.0):
        x = left + frac * plot_w
        body.append(f'<line x1="{x:.1f}" y1="{axis_y}" x2="{x:.1f}" y2="{axis_y + 5}" stroke="{GRID}"/>')
        body.append(f'<text x="{x:.1f}" y="{axis_y + 19}" font-size="10" fill="{MUTED}" '
                    f'text-anchor="middle">{vmax * frac / 1000:.1f}s</text>')
    body.append(f'<text x="24" y="{axis_y + 44}" font-size="11" fill="{MUTED}">'
                f'Dashed line marks p95. Generated by tests/acceptance/make_charts.py.</text>')

    write_svg(out / "latency.svg", width, height, "\n".join(body))


def main() -> int:
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    csv_path, out_dir = sys.argv[1], Path(sys.argv[2])
    rows = load(csv_path)
    if not rows:
        print("no rows", file=sys.stderr)
        return 1
    scenarios_chart(rows, out_dir)
    latency_chart(rows, out_dir)
    passed = sum(1 for r in rows if r["result"] == "PASS")
    print(f"wrote {out_dir}/scenarios.svg and {out_dir}/latency.svg "
          f"({passed}/{len(rows)} passed)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
