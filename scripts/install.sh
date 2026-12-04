#!/bin/sh
set -eu

REPO="mega-blastoise/deckvault"
INSTALL_DIR="${JOHTO_INSTALL_DIR:-$HOME/.local/share/johto}"
BIN_DIR="${JOHTO_BIN_DIR:-$HOME/.local/bin}"

# Detect platform
OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"
case "$OS-$ARCH" in
  linux-x86_64)   SUFFIX="linux-x64"   ;;
  linux-aarch64)  SUFFIX="linux-arm64" ;;
  darwin-x86_64)  SUFFIX="darwin-x64"  ;;
  darwin-arm64)   SUFFIX="darwin-arm64";;
  *) echo "Unsupported platform: $OS-$ARCH (supported: linux-x64, linux-arm64, darwin-x64, darwin-arm64)" >&2; exit 1 ;;
esac

# Resolve release tag. Accept JOHTO_VERSION as bare version (0.1.1), v-prefixed (v0.1.1),
# or full tag (johto/v0.1.1); fall back to GitHub's latest-release API.
RAW_TAG="${JOHTO_VERSION:-$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" | grep '"tag_name"' | head -n1 | cut -d'"' -f4)}"
[ -z "$RAW_TAG" ] && { echo "Failed to resolve release tag" >&2; exit 1; }

VERSION="${RAW_TAG#johto/v}"
VERSION="${VERSION#v}"
TAG="johto/v$VERSION"

URL="https://github.com/$REPO/releases/download/$TAG/johto-$VERSION-$SUFFIX.tar.gz"

mkdir -p "$INSTALL_DIR/bin" "$BIN_DIR"
echo "Downloading $URL ..."
curl -fsSL "$URL" | tar -xz -C "$INSTALL_DIR"
chmod +x "$INSTALL_DIR/bin/johto" "$INSTALL_DIR/bin/pokemon-mcp-server"

ln -sf "$INSTALL_DIR/bin/johto"              "$BIN_DIR/johto"
ln -sf "$INSTALL_DIR/bin/pokemon-mcp-server" "$BIN_DIR/pokemon-mcp-server"

# Fetch card data: the @johto-ai/tcg-data snapshot published by pokemon-tcg-client,
# versioned independently. Until tcg-data 1.0 its snapshots ship under the `preview`
# dist-tag; JOHTO_DATA_TAG selects another dist-tag or an exact version.
DATA_TAG="${JOHTO_DATA_TAG:-preview}"
DATA_VERSION="$(curl -fsSL "https://registry.npmjs.org/@johto-ai/tcg-data/$DATA_TAG" | grep -o '"version":"[^"]*"' | head -n1 | cut -d'"' -f4)"
[ -z "$DATA_VERSION" ] && { echo "Failed to resolve @johto-ai/tcg-data@$DATA_TAG" >&2; exit 1; }
DATA_URL="https://registry.npmjs.org/@johto-ai/tcg-data/-/tcg-data-$DATA_VERSION.tgz"
DATA_DIR="$INSTALL_DIR/tcg-data"
mkdir -p "$DATA_DIR"
echo "Downloading @johto-ai/tcg-data $DATA_VERSION ..."
curl -fsSL "$DATA_URL" | tar -xz -C "$DATA_DIR" --strip-components=1

# Write default config so the CLI can locate the MCP server and card database.
# Environment variables JOHTO_MCP_SERVER_PATH and JOHTO_DB_PATH take precedence
# over the config file at runtime, but the config file provides sensible defaults
# for users who install via curl | sh and never set env vars.
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/johto"
CONFIG_FILE="$CONFIG_DIR/config.toml"
MCP_PATH="$INSTALL_DIR/bin/pokemon-mcp-server"
DB_PATH="$INSTALL_DIR/tcg-data/data/pokemon-data.sqlite3.db"
DECKS_DIR="$HOME/johto/decks"

mkdir -p "$CONFIG_DIR" "$DECKS_DIR"
if [ ! -f "$CONFIG_FILE" ]; then
  cat > "$CONFIG_FILE" <<TOML
[paths]
mcp_server = "$MCP_PATH"
card_data = "$DB_PATH"
decks_dir = "$DECKS_DIR"

[defaults]
provider = "anthropic"
TOML
  echo "Config written to $CONFIG_FILE"
elif grep -q 'card-data/data/pokemon-data.sqlite3.db' "$CONFIG_FILE"; then
  # johto >= 0.2.0 rejects the retired @johto-ai/card-data database; repoint it.
  sed "s|card_data = \".*card-data/data/pokemon-data.sqlite3.db\"|card_data = \"$DB_PATH\"|" "$CONFIG_FILE" > "$CONFIG_FILE.tmp" \
    && mv "$CONFIG_FILE.tmp" "$CONFIG_FILE"
  echo "Existing config at $CONFIG_FILE now points card_data at @johto-ai/tcg-data"
else
  echo "Existing config found at $CONFIG_FILE — skipping"
fi

echo
echo "johto v$VERSION (card data @johto-ai/tcg-data $DATA_VERSION) installed to $INSTALL_DIR"
echo "Symlinked to $BIN_DIR/johto"
echo
case ":$PATH:" in
  *":$BIN_DIR:"*) ;;
  *) echo "WARNING: $BIN_DIR is not on your PATH. Add this to your shell profile:"; echo "  export PATH=\"$BIN_DIR:\$PATH\"" ;;
esac
echo
echo "Run 'johto init' to set up your config."
