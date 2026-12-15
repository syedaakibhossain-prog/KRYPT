#!/usr/bin/env python3
"""Package editors/vscode-krypt into a standard VS Code .vsix archive with zero npm dependencies."""

import json
import sys
import zipfile
from pathlib import Path
from xml.sax.saxutils import escape

EXT_DIR = Path(__file__).resolve().parent


def build_content_types() -> str:
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">\n'
        '  <Default Extension=".json" ContentType="application/json" />\n'
        '  <Default Extension=".js" ContentType="application/javascript" />\n'
        '  <Default Extension=".md" ContentType="text/markdown" />\n'
        '  <Default Extension=".png" ContentType="image/png" />\n'
        '  <Default Extension=".vsixmanifest" ContentType="text/xml" />\n'
        "</Types>\n"
    )


def build_manifest(pkg: dict) -> str:
    publisher = escape(pkg["publisher"])
    name = escape(pkg["name"])
    version = escape(pkg["version"])
    display_name = escape(pkg.get("displayName", name))
    description = escape(pkg.get("description", ""))
    categories = escape(",".join(pkg.get("categories", ["Programming Languages"])))
    repo_url = escape((pkg.get("repository") or {}).get("url", ""))
    icon_entry = ""
    if pkg.get("icon"):
        icon_path = escape(f"extension/{pkg['icon']}")
        icon_entry = f'    <Icon Path="{icon_path}" />\n'
    return f"""<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011" xmlns:d="http://schemas.microsoft.com/developer/vsx-schema-design/2011">
  <Metadata>
    <Identity Language="en-US" Id="{name}" Version="{version}" Publisher="{publisher}" />
    <DisplayName>{display_name}</DisplayName>
    <Description xml:space="preserve">{description}</Description>
    <Categories>{categories}</Categories>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="{escape(pkg['engines']['vscode'])}" />
      <Property Id="Microsoft.VisualStudio.Services.Links.Source" Value="{repo_url}" />
    </Properties>
{icon_entry}  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code" />
  </Installation>
  <Dependencies />
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Content.Details" Path="extension/README.md" Addressable="true" />
    <Asset Type="Microsoft.VisualStudio.Services.Icons.Default" Path="extension/icon.png" Addressable="true" />
  </Assets>
</PackageManifest>
"""


def main() -> int:
    pkg = json.loads((EXT_DIR / "package.json").read_text(encoding="utf-8"))
    out_name = f"{pkg['name']}-{pkg['version']}.vsix"
    out_path = EXT_DIR / out_name

    excluded = {out_name, Path(__file__).name}
    with zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("[Content_Types].xml", build_content_types())
        zf.writestr("extension.vsixmanifest", build_manifest(pkg))
        for item in sorted(EXT_DIR.rglob("*")):
            if not item.is_file():
                continue
            rel = item.relative_to(EXT_DIR)
            if rel.name in excluded or rel.suffix == ".vsix":
                continue
            arcname = f"extension/{rel.as_posix()}"
            zf.write(item, arcname)

    print(f"Created {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
