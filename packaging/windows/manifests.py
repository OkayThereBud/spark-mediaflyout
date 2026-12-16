"""Writes the winget and Scoop files for a release.

python3 manifests.py <version> <licence> <project page> <url of the folder with the files> <dist folder>
"""
import hashlib, json, pathlib, sys

version, licence, home, url, dist = sys.argv[1:]
dist = pathlib.Path(dist)
base = f"spark-mediaflyout-{version}-windows-x64"
about = "Shows and controls what is playing"


def digest(name):
    return hashlib.sha256((dist / name).read_bytes()).hexdigest()


if (dist / f"{base}.zip").exists():
    scoop = {
        "version": version,
        "description": about,
        "homepage": home,
        "license": licence,
        "architecture": {"64bit": {"url": f"{url}/{base}.zip", "hash": digest(f"{base}.zip"), "extract_dir": base}},
        "pre_uninstall": 'if (Test-Path "$dir\\spark-mediaflyout.exe") { & "$dir\\spark-mediaflyout.exe" quit | Out-Null }',
        "bin": "spark-mediaflyout.exe",
        "shortcuts": [["spark-mediaflyout.exe", "Spark Media Flyout"]],
    }
    (dist / "scoop").mkdir(exist_ok=True)
    (dist / "scoop/spark-mediaflyout.json").write_text(json.dumps(scoop, indent=4) + "\n", newline="\n")

if (dist / f"{base}-setup.exe").exists():
    folder = dist / "winget"
    folder.mkdir(exist_ok=True)
    ident = "Spark.MediaFlyout"

    def write(suffix, kind, body):
        text = (f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.{kind}.1.10.0.schema.json\n"
                f"PackageIdentifier: {ident}\nPackageVersion: {version}\n{body}"
                f"ManifestType: {kind}\nManifestVersion: 1.10.0\n")
        (folder / f"{ident}{suffix}.yaml").write_text(text, newline="\n")

    write("", "version", "DefaultLocale: en-US\n")
    write(".locale.en-US", "defaultLocale",
          f"PackageLocale: en-US\nPublisher: Spark\nPackageName: Spark Media Flyout\n"
          f"PackageUrl: {home}\nLicense: {licence}\nLicenseUrl: {home}/blob/main/LICENSE\nShortDescription: {about}\n")
    write(".installer", "installer",
          "Platform:\n- Windows.Desktop\nMinimumOSVersion: 10.0.17763.0\nInstallerType: nullsoft\nScope: user\n"
          "UpgradeBehavior: install\nInstallers:\n- Architecture: x64\n"
          f"  InstallerUrl: {url}/{base}-setup.exe\n  InstallerSha256: {digest(f'{base}-setup.exe').upper()}\n")
