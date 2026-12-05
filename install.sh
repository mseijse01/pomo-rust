#!/bin/sh
# Install the latest pomo release on macOS or Linux.
#   curl -fsSL https://raw.githubusercontent.com/mseijse01/pomo-rust/main/install.sh | sh
# Set POMO_INSTALL_DIR to choose where the binary goes (default: ~/.local/bin).
set -eu

REPO="mseijse01/pomo-rust"
INSTALL_DIR="${POMO_INSTALL_DIR:-$HOME/.local/bin}"

case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Darwin-x86_64) target=x86_64-apple-darwin ;;
    Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
    *)
        echo "pomo: no prebuilt binary for $(uname -s) $(uname -m)." >&2
        echo "Build from source instead: cargo install --git https://github.com/$REPO" >&2
        exit 1
        ;;
esac

asset="pomo-$target.tar.gz"
url="https://github.com/$REPO/releases/latest/download/$asset"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "Downloading $asset..."
curl -fsSL "$url" -o "$tmp/$asset"
curl -fsSL "$url.sha256" -o "$tmp/$asset.sha256"

expected="$(cut -d ' ' -f 1 < "$tmp/$asset.sha256")"
if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "$tmp/$asset" | cut -d ' ' -f 1)"
else
    actual="$(shasum -a 256 "$tmp/$asset" | cut -d ' ' -f 1)"
fi
if [ "$expected" != "$actual" ]; then
    echo "pomo: checksum mismatch, aborting." >&2
    exit 1
fi

tar -xzf "$tmp/$asset" -C "$tmp"
mkdir -p "$INSTALL_DIR"
mv "$tmp/pomo" "$INSTALL_DIR/pomo"
chmod +x "$INSTALL_DIR/pomo"
echo "Installed pomo to $INSTALL_DIR/pomo"

case ":$PATH:" in
    *":$INSTALL_DIR:"*) ;;
    *) echo "Add $INSTALL_DIR to your PATH, e.g.: echo 'export PATH=\"$INSTALL_DIR:\$PATH\"' >> ~/.zshrc" ;;
esac
