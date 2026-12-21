import hashlib
import platform
import subprocess
import tarfile
import tempfile
import tomllib
import urllib.request
import zipfile
from pathlib import Path

pin = tomllib.loads(Path("tools/tbls.toml").read_text())
target = Path("tools/bin/tbls")
if target.is_file():
    result = subprocess.run(
        [str(target.resolve()), "version"], capture_output=True, text=True, check=False
    )
    if result.returncode == 0 and result.stdout.strip() == pin["version"]:
        print(f"tbls {pin['version']} already installed")
        raise SystemExit(0)
system = {"Linux": "linux", "Darwin": "darwin"}.get(platform.system())
arch = {"x86_64": "amd64", "AMD64": "amd64", "aarch64": "arm64", "arm64": "arm64"}.get(
    platform.machine()
)
if not system or not arch:
    raise SystemExit("TBLS.UNSUPPORTED_PLATFORM")
extension = "zip" if system == "darwin" else "tar.gz"
archive = f"tbls_v{pin['version']}_{system}_{arch}.{extension}"
url = f"https://github.com/k1LoW/tbls/releases/download/v{pin['version']}/{archive}"
with tempfile.TemporaryDirectory() as temporary:
    download = Path(temporary) / archive
    with urllib.request.urlopen(url, timeout=60) as response:
        download.write_bytes(response.read())
    digest = hashlib.sha256(download.read_bytes()).hexdigest()
    if digest != pin["sha256"][system + "_" + arch]:
        raise SystemExit("TBLS.CHECKSUM_MISMATCH")
    if extension == "zip":
        with zipfile.ZipFile(download) as bundle:
            binary = bundle.read("tbls")
    else:
        with tarfile.open(download, "r:gz") as bundle:
            binary = bundle.extractfile("tbls").read()
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(binary)
    target.chmod(0o755)
