#!/usr/bin/env python3
"""Generate mdBook source chapters from README.md, docs.md, and docs/SPEC.md."""

from pathlib import Path
import re
import shutil

ROOT = Path(__file__).resolve().parents[2]
BOOK_SRC = ROOT / "docs" / "book-src"
REPO_BLOB_BASE = "https://github.com/syedaakibhossain-prog/KRYPT/tree/main"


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


def rewrite_readme_links(readme_text: str, first_chapter_file: str) -> str:
    replacements = {
        "(docs.md)": f"({first_chapter_file})",
        "(docs/SPEC.md)": "(spec.md)",
        "(editors/vscode-krypt/README.md)": f"({REPO_BLOB_BASE}/editors/vscode-krypt/README.md)",
        "(src/)": f"({REPO_BLOB_BASE}/src)",
        "(examples/)": f"({REPO_BLOB_BASE}/examples)",
        "(tests/)": f"({REPO_BLOB_BASE}/tests)",
        "(.github/workflows/)": f"({REPO_BLOB_BASE}/.github/workflows)",
    }
    for old, new in replacements.items():
        readme_text = readme_text.replace(old, new)
    return readme_text


def main() -> None:
    if BOOK_SRC.exists():
        shutil.rmtree(BOOK_SRC)
    BOOK_SRC.mkdir(parents=True, exist_ok=True)

    docs_text = (ROOT / "docs.md").read_text(encoding="utf-8")
    chapters = split_docs_chapters(docs_text)
    if not chapters:
        raise RuntimeError("No numbered '## N. Title' chapters found in docs.md")

    chapter_entries = []
    for num, title, body_lines in chapters:
        filename = f"ch{num:02d}-{slugify(title)}.md"
        # Trim leading/trailing blank lines or horizontal rules
        while body_lines and body_lines[-1].strip() in ("", "---"):
            body_lines.pop()
        while body_lines and body_lines[0].strip() == "":
            body_lines.pop(0)

        content = f"# {num}. {title}\n\n" + "\n".join(body_lines) + "\n"
        (BOOK_SRC / filename).write_text(content, encoding="utf-8")
        chapter_entries.append((num, title, filename))

    readme_text = (ROOT / "README.md").read_text(encoding="utf-8")
    intro_text = rewrite_readme_links(readme_text, chapter_entries[0][2])
    (BOOK_SRC / "introduction.md").write_text(intro_text, encoding="utf-8")

    spec_path = ROOT / "docs" / "SPEC.md"
    if spec_path.exists():
        (BOOK_SRC / "spec.md").write_text(spec_path.read_text(encoding="utf-8"), encoding="utf-8")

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

    (BOOK_SRC / "SUMMARY.md").write_text("\n".join(summary_lines) + "\n", encoding="utf-8")
    print(f"Generated {len(chapter_entries)} chapters in {BOOK_SRC}")


if __name__ == "__main__":
    main()
