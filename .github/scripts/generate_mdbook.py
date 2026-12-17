#!/usr/bin/env python3
"""Generate the mdBook introduction, language guide and reference pages."""

from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[2]
BOOK_SRC = ROOT / "docs" / "book-src"
REPO = "https://github.com/syedaakibhossain-prog/KRYPT"


def slugify(text: str) -> str:
    text = text.lower()
    text = re.sub(r"`([^`]*)`", r"\1", text)
    text = re.sub(r"[^a-z0-9]+", "-", text)
    return text.strip("-")


def split_docs_chapters(docs_text: str):
    lines = docs_text.splitlines()
    chapters = []
    current_num = None
    current_title = None
    current_lines = []
    in_fence = False

    heading_re = re.compile(r"^##\s+(\d+)\.\s+(.+?)\s*$")

    for line in lines:
        stripped = line.lstrip()
        if stripped.startswith("```"):
            in_fence = not in_fence

        if not in_fence:
            match = heading_re.match(line)
            if match:
                if current_num is not None:
                    chapters.append((current_num, current_title, current_lines))
                current_num = int(match.group(1))
                current_title = match.group(2)
                current_lines = []
                continue

        if current_num is not None:
            current_lines.append(line)

    if current_num is not None:
        chapters.append((current_num, current_title, current_lines))

    return chapters


def rewrite_links(text: str, first_chapter: str) -> str:
    """Map repository links to book pages or the corresponding GitHub path."""
    pages = {
        "docs.md": first_chapter,
        "docs/SPEC.md": "spec.md",
        "docs/STABILIZATION.md": "stabilization.md",
        "runtime/README.md": "native-runtime.md",
    }

    def replace(match):
        path = match.group(1)
        if path in pages:
            return f"]({pages[path]})"
        kind = "tree" if path.endswith("/") else "blob"
        return f"]({REPO}/{kind}/main/{path.rstrip('/')})"

    return re.sub(r"\]\(((?:examples|editors|runtime|stdlib|src|tests|\.github|docs)/[\w./-]*|docs\.md)\)", replace, text)


def main() -> None:
    BOOK_SRC.mkdir(parents=True, exist_ok=True)

    docs_text = (ROOT / "docs.md").read_text(encoding="utf-8")
    chapters = split_docs_chapters(docs_text)
    if not chapters:
        raise RuntimeError("No numbered '## N. Title' chapters found in docs.md")

    first_chapter = f"ch{chapters[0][0]:02d}-{slugify(chapters[0][1])}.md"
    chapter_entries = []
    for num, title, body_lines in chapters:
        filename = f"ch{num:02d}-{slugify(title)}.md"
        # Preserve the published chapter URL when the list of packages changes.
        if num == 20:
            filename = "ch20-core-standard-library-std-fs-std-io-std-env-operator.md"
        # Trim leading/trailing blank lines or horizontal rules
        while body_lines and body_lines[-1].strip() in ("", "---"):
            body_lines.pop()
        while body_lines and body_lines[0].strip() == "":
            body_lines.pop(0)

        content = f"# {num}. {title}\n\n" + "\n".join(body_lines) + "\n"
        (BOOK_SRC / filename).write_text(rewrite_links(content, first_chapter), encoding="utf-8")
        chapter_entries.append((num, title, filename))

    readme_text = (ROOT / "README.md").read_text(encoding="utf-8")
    intro_text = rewrite_links(readme_text, first_chapter)
    (BOOK_SRC / "introduction.md").write_text(intro_text, encoding="utf-8")

    spec_path = ROOT / "docs" / "SPEC.md"
    if spec_path.exists():
        (BOOK_SRC / "spec.md").write_text(spec_path.read_text(encoding="utf-8"), encoding="utf-8")

    audit = (ROOT / "docs" / "STABILIZATION.md").read_text(encoding="utf-8")
    (BOOK_SRC / "stabilization.md").write_text(audit.replace("](SPEC.md)", "](spec.md)"), encoding="utf-8")

    runtime = (ROOT / "runtime" / "README.md").read_text(encoding="utf-8")
    (BOOK_SRC / "native-runtime.md").write_text(runtime, encoding="utf-8")

    benchmark = (ROOT / "benchmarks" / "results" / "report.md").read_text(encoding="utf-8")
    (BOOK_SRC / "benchmarks.md").write_text(benchmark, encoding="utf-8")

    summary_lines = [
        "# Summary",
        "",
        "[Introduction](introduction.md)",
        "",
        "# Language Guide",
        "",
    ]
    for num, title, filename in chapter_entries:
        summary_lines.append(f"- [{num}. {title}]({filename})")

    if spec_path.exists():
        summary_lines.extend([
            "",
            "# Reference",
            "",
            "- [Language Specification](spec.md)",
        ])

    summary_lines.append("- [Native C99 interface](native-runtime.md)")
    summary_lines.append("- [v1.0.0 stabilization report](stabilization.md)")
    summary_lines.append("- [Matrix benchmarks](benchmarks.md)")
    (BOOK_SRC / "SUMMARY.md").write_text("\n".join(summary_lines) + "\n", encoding="utf-8")
    print(f"Generated {len(chapter_entries)} chapters in {BOOK_SRC}")


if __name__ == "__main__":
    main()
