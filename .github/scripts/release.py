import argparse
import hashlib
import json
import os
import re
import subprocess
import tomllib
from datetime import datetime, timezone
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
VERSION_PATTERN = re.compile(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)")

UPDATER_PLATFORMS = {
    "darwin-aarch64": (
        "Clickey_{version}_aarch64.app.tar.gz",
        "Clickey_{version}_aarch64.app.tar.gz.sig",
    ),
    "windows-x86_64": (
        "Clickey_{version}_x64.msi",
        "Clickey_{version}_x64.msi.sig",
    ),
}


def version_parts(value):
    match = VERSION_PATTERN.fullmatch(value)
    return tuple(map(int, match.groups())) if match else None


def project_version():
    package = json.loads((ROOT / "package.json").read_text(encoding="utf-8"))
    npm_lock = json.loads((ROOT / "package-lock.json").read_text(encoding="utf-8"))
    tauri = json.loads(
        (ROOT / "src-tauri/tauri.conf.json").read_text(encoding="utf-8")
    )
    with (ROOT / "src-tauri/Cargo.toml").open("rb") as file:
        crate = tomllib.load(file)["package"]
    with (ROOT / "src-tauri/Cargo.lock").open("rb") as file:
        cargo_lock = tomllib.load(file)
    locked_crate = next(
        (p for p in cargo_lock["package"] if p["name"] == crate["name"] and "source" not in p),
        {},
    )
    version = package["version"]
    if not isinstance(version, str) or version_parts(version) is None:
        raise SystemExit("package.json must have a stable major.minor.patch version.")
    versions = {
        "package-lock.json": npm_lock.get("version"),
        "package-lock.json (root package)": npm_lock["packages"][""].get("version"),
        "src-tauri/tauri.conf.json": tauri.get("version"),
        "src-tauri/Cargo.toml": crate.get("version"),
        "src-tauri/Cargo.lock": locked_crate.get("version"),
    }
    mismatches = [
        f"  {path}: {value!r}" for path, value in versions.items() if value != version
    ]
    if mismatches:
        raise SystemExit(
            f"Expected version {version} from package.json:\n" + "\n".join(mismatches)
        )
    return version


def write_github_output(values):
    github_output = os.environ.get("GITHUB_OUTPUT")
    if not github_output:
        return
    with Path(github_output).open("a", encoding="utf-8") as output:
        for key, value in values.items():
            output.write(f"{key}={value}\n")


def gh(*args):
    return subprocess.run(
        ["gh", *args], cwd=ROOT, check=True, text=True, stdout=subprocess.PIPE
    ).stdout.strip()


def github_releases():
    repo = os.environ["GITHUB_REPOSITORY"]
    pages = json.loads(
        gh("api", "--paginate", "--slurp", f"repos/{repo}/releases?per_page=100")
    )
    return [release for page in pages for release in page]


def is_published_release(tag, releases):
    return any(
        not release["draft"] and release["tag_name"] == tag for release in releases
    )


def resolve_release_trigger(version):
    event = os.environ.get("GITHUB_EVENT_NAME", "")
    ref = os.environ.get("GITHUB_REF", "")
    expected_tag = f"v{version}"

    if event == "push" and ref.startswith("refs/tags/"):
        tag = ref.removeprefix("refs/tags/")
        if not tag.startswith("v") or version_parts(tag.removeprefix("v")) is None:
            raise SystemExit(
                f"Tag {tag!r} must match stable semantic version format vX.Y.Z."
            )
        if tag != expected_tag:
            raise SystemExit(
                f"Tag {tag} does not match project version {version} (expected {expected_tag}).\n"
                "Sync the 5 version files before tagging."
            )
        return tag, True

    if event == "workflow_dispatch":
        input_tag = os.environ.get("INPUT_TAG", "").strip()
        tag = input_tag or expected_tag
        if tag != expected_tag:
            raise SystemExit(
                f"Requested tag {tag} does not match project version {version} (expected {expected_tag})."
            )
        publish_flag = (
            os.environ.get("INPUT_PUBLISH", "false").strip().lower() == "true"
        )
        return tag, publish_flag

    raise SystemExit(
        f"Release workflow must be triggered by a vX.Y.Z tag push or workflow_dispatch (got event={event!r}, ref={ref!r})."
    )


def check_version(version):
    write_github_output({"version": version})
    print(f"Clickey version OK: {version}")


def plan(version):
    tag, publish_flag = resolve_release_trigger(version)
    if publish_flag and is_published_release(tag, github_releases()):
        print(f"Clickey {tag}: release already published; publish step will skip.")
    else:
        mode = "publish release" if publish_flag else "dry-run build only"
        print(f"Clickey {tag}: {mode}")
    write_github_output(
        {
            "tag": tag,
            "version": version,
            "publish": str(publish_flag).lower(),
        }
    )


def verify_tag(tag, commit):
    repo = os.environ["GITHUB_REPOSITORY"]
    refs = json.loads(gh("api", f"repos/{repo}/git/matching-refs/tags/{tag}"))
    ref = next((ref for ref in refs if ref["ref"] == f"refs/tags/{tag}"), None)
    if ref is None:
        return
    target = ref["object"]
    while target["type"] == "tag":
        annotation = json.loads(gh("api", f"repos/{repo}/git/tags/{target['sha']}"))
        target = annotation["object"]
    if target["type"] != "commit" or target["sha"] != commit:
        raise SystemExit(f"{tag} points to {target['sha']}, expected commit {commit}.")


def verify_uploads(tag, installers):
    assets = json.loads(gh("release", "view", tag, "--json", "assets"))["assets"]
    uploaded = {asset["name"]: asset for asset in assets}
    if uploaded.keys() != {installer.name for installer in installers}:
        raise SystemExit(f"{tag} has unexpected release assets: {', '.join(uploaded)}")
    for installer in installers:
        with installer.open("rb") as file:
            digest = "sha256:" + hashlib.file_digest(file, "sha256").hexdigest()
        asset = uploaded[installer.name]
        if asset["state"] != "uploaded" or asset["digest"] != digest:
            raise SystemExit(f"Could not verify the uploaded {installer.name}.")


def updater_enabled():
    return os.environ.get("UPDATER_ENABLED", "").strip().lower() == "true"


def updater_assets(version):
    return [
        ROOT / "release-assets" / f"Clickey_{version}_aarch64.app.tar.gz",
        ROOT / "release-assets" / f"Clickey_{version}_aarch64.app.tar.gz.sig",
        ROOT / "release-assets" / f"Clickey_{version}_x64.msi.sig",
    ]


def write_latest_json(version, tag, repo):
    base_url = f"https://github.com/{repo}/releases/download/{tag}"
    platforms = {}
    for target, (artifact, signature) in UPDATER_PLATFORMS.items():
        signature_path = ROOT / "release-assets" / signature.format(version=version)
        platforms[target] = {
            "url": f"{base_url}/{artifact.format(version=version)}",
            "signature": signature_path.read_text(encoding="utf-8").strip(),
        }
    payload = {
        "version": version,
        "pub_date": datetime.now(timezone.utc)
        .replace(microsecond=0)
        .isoformat()
        .replace("+00:00", "Z"),
        "platforms": platforms,
    }
    path = ROOT / "release-assets" / "latest.json"
    path.write_text(
        json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8"
    )
    return path


def publish(version):
    tag, publish_flag = resolve_release_trigger(version)
    if not publish_flag:
        print(f"Skipping {tag}: publish_release is false (dry-run).")
        return

    releases = github_releases()
    if is_published_release(tag, releases):
        print(f"Skipping {tag}: already published.")
        return

    dmg_asset = ROOT / "release-assets" / f"Clickey_{version}_aarch64.dmg"
    assets = [
        dmg_asset,
        ROOT / "release-assets" / f"Clickey_{version}_x64.msi",
        ROOT / "release-assets" / f"Clickey_{version}_linux_x64.tar.gz",
    ]
    if updater_enabled():
        assets.extend(updater_assets(version))
    for asset in assets:
        if not asset.is_file() or asset.stat().st_size == 0:
            raise SystemExit(f"Missing installer: {asset.name}")
    if updater_enabled():
        assets.append(write_latest_json(version, tag, os.environ["GITHUB_REPOSITORY"]))

    commit = os.environ["GITHUB_SHA"]
    verify_tag(tag, commit)
    draft = next((r for r in releases if r["draft"] and r["tag_name"] == tag), None)
    if draft is None:
        gh(
            "release",
            "create",
            tag,
            "--draft",
            "--target",
            commit,
            "--title",
            f"Clickey {tag}",
            "--generate-notes",
        )
    elif (
        draft["target_commitish"] != commit
        or draft["author"]["login"] != "github-actions[bot]"
    ):
        raise SystemExit(f"{tag} already has a draft from another commit or author.")

    gh("release", "upload", tag, *(str(path) for path in assets), "--clobber")
    verify_uploads(tag, assets)
    print(gh("release", "edit", tag, "--draft=false", "--latest"))

    with dmg_asset.open("rb") as file:
        dmg_sha256 = hashlib.file_digest(file, "sha256").hexdigest()
    write_github_output(
        {
            "published": "true",
            "version": version,
            "dmg_sha256": dmg_sha256,
        }
    )


def render_cask(version, repo, sha256, output_path=None):
    if version_parts(version) is None:
        raise SystemExit(f"Invalid version for Homebrew Cask: {version!r}")
    if not re.fullmatch(r"[0-9a-fA-F]{64}", sha256):
        raise SystemExit(f"Invalid SHA-256 digest: {sha256!r}")
    owner = repo.split("/", 1)[0]
    content = f"""cask "clickey" do
  version "{version}"
  sha256 "{sha256.lower()}"

  url "https://github.com/{repo}/releases/download/v#{{version}}/Clickey_#{{version}}_aarch64.dmg"
  name "Clickey"
  desc "Keyboard-driven cursor control"
  homepage "https://github.com/{repo}"

  livecheck do
    url :url
    strategy :github_latest
  end

  auto_updates true
  depends_on arch: :arm64
  depends_on :macos

  app "Clickey.app"

  zap trash: [
    "~/Library/Application Support/com.xhugoliu.clickey",
    "~/Library/Caches/com.xhugoliu.clickey",
    "~/Library/Logs/com.xhugoliu.clickey",
    "~/Library/Preferences/com.xhugoliu.clickey.plist",
    "~/Library/WebKit/com.xhugoliu.clickey",
  ]

  caveats <<~EOS
    Grant Accessibility permission in:
      System Settings -> Privacy & Security -> Accessibility -> Clickey

    This release is ad-hoc signed (not Apple-notarized). If macOS Gatekeeper blocks launch:
      xattr -dr com.apple.quarantine /Applications/Clickey.app
    Or install with:
      brew install --cask --no-quarantine {owner}/tap/clickey
  EOS
end
"""
    if output_path:
        dest = Path(output_path)
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(content, encoding="utf-8")
    else:
        print(content, end="")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Validate and publish a Clickey release.")
    subparsers = parser.add_subparsers(dest="command", required=True)
    subparsers.add_parser("check-version")
    subparsers.add_parser("plan")
    subparsers.add_parser("publish")
    cask_parser = subparsers.add_parser("render-cask")
    cask_parser.add_argument("--version", default=None)
    cask_parser.add_argument("--repo", default="xhugoliu/clickey")
    cask_parser.add_argument("--sha256", required=True)
    cask_parser.add_argument("--output", default=None)

    args = parser.parse_args()
    if args.command == "check-version":
        check_version(project_version())
    elif args.command == "plan":
        plan(project_version())
    elif args.command == "publish":
        publish(project_version())
    elif args.command == "render-cask":
        render_cask(
            args.version or project_version(),
            args.repo,
            args.sha256,
            args.output,
        )
