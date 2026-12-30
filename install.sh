#!/usr/bin/env sh
# espal installer
# Usage: curl -sSf https://raw.githubusercontent.com/yarrib/espalier/main/install.sh | sh
# Options:
#   --platform linux   Force Linux target
#   --platform macos   Force macOS target
set -eu

REPO="yarrib/espalier"
GITHUB_API="https://api.github.com/repos/${REPO}/releases/latest"
GITHUB_RELEASES="https://github.com/${REPO}/releases/download"
INSTALL_DIR="${HOME}/.local/bin"

# --- Parse args ---

PLATFORM_OVERRIDE=""
for arg in "$@"; do
  case "${arg}" in
    linux|macos) PLATFORM_OVERRIDE="${arg}" ;;
    --platform=linux) PLATFORM_OVERRIDE="linux" ;;
    --platform=macos) PLATFORM_OVERRIDE="macos" ;;
  esac
done

# --- OS / arch detection ---

OS="$(uname -s)"
ARCH="$(uname -m)"

EFFECTIVE_OS="${PLATFORM_OVERRIDE:-}"
if [ -z "${EFFECTIVE_OS}" ]; then
  case "${OS}" in
    Linux)  EFFECTIVE_OS="linux" ;;
    Darwin) EFFECTIVE_OS="macos" ;;
    *)
      echo "Unsupported OS: ${OS}"
      echo "Download manually from https://github.com/${REPO}/releases"
      exit 1
      ;;
  esac
fi

case "${EFFECTIVE_OS}" in
  linux)
    case "${ARCH}" in
      x86_64)        TARGET="linux-x86_64" ;;
      aarch64|arm64) TARGET="linux-aarch64" ;;
      *)
        echo "Unsupported Linux architecture: ${ARCH}"
        echo "Download manually from https://github.com/${REPO}/releases"
        exit 1
        ;;
    esac
    ;;
  macos)
    case "${ARCH}" in
      arm64)  TARGET="macos-aarch64" ;;
      x86_64) TARGET="macos-x86_64" ;;
      *)
        echo "Unsupported macOS architecture: ${ARCH}"
        echo "Download manually from https://github.com/${REPO}/releases"
        exit 1
        ;;
    esac
    ;;
  *)
    echo "Unsupported platform: ${EFFECTIVE_OS}. Use --platform linux or --platform macos."
    exit 1
    ;;
esac

# --- Fetch latest release tag ---

echo "Fetching latest espal release..."

if command -v curl >/dev/null 2>&1; then
  TAG="$(curl -sSfL "${GITHUB_API}" | grep '"tag_name"' | sed 's/.*"tag_name": *"\([^"]*\)".*/\1/')"
elif command -v wget >/dev/null 2>&1; then
  TAG="$(wget -qO- "${GITHUB_API}" | grep '"tag_name"' | sed 's/.*"tag_name": *"\([^"]*\)".*/\1/')"
else
  echo "Error: curl or wget is required."
  exit 1
fi

if [ -z "${TAG}" ]; then
  echo "Error: could not determine latest release tag."
  echo "Check https://github.com/${REPO}/releases"
  exit 1
fi

# --- Download binary ---

BINARY_NAME="espal-${TARGET}"
BINARY_URL="${GITHUB_RELEASES}/${TAG}/${BINARY_NAME}"

echo "Installing espal ${TAG} for ${TARGET}..."

TMP_FILE="$(mktemp)"
trap 'rm -f "${TMP_FILE}"' EXIT

download_failed() {
  echo "Error: could not download ${BINARY_NAME} for ${TAG}."
  echo "It may not be attached to this release yet (macOS builds can arrive later)."
  echo "See https://github.com/${REPO}/releases, or build it with Rust:"
  echo "  cargo install --git https://github.com/${REPO} --tag ${TAG} espal-cli"
  exit 1
}

if command -v curl >/dev/null 2>&1; then
  curl -sSfL "${BINARY_URL}" -o "${TMP_FILE}" || download_failed
else
  wget -qO "${TMP_FILE}" "${BINARY_URL}" || download_failed
fi

# --- Install ---

mkdir -p "${INSTALL_DIR}"
chmod +x "${TMP_FILE}"
mv "${TMP_FILE}" "${INSTALL_DIR}/espal"

# --- Verify ---

echo ""
echo "espal installed to ${INSTALL_DIR}/espal"

# Warn if INSTALL_DIR is not on PATH
case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    echo ""
    echo "Note: ${INSTALL_DIR} is not on your PATH."
    echo "Add this to your shell profile:"
    echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac

"${INSTALL_DIR}/espal" --version

# --- Offer to connect coding agents ---

ESPAL_BIN="${INSTALL_DIR}/espal"

echo ""
echo "espal works with coding agents such as Claude Code, Copilot, Cursor and Codex."

# Only prompt when a terminal is attached. With \`curl ... | sh\` stdin is the
# pipe, so read from /dev/tty if it's available; otherwise just print the hint.
if [ -r /dev/tty ]; then
  printf "Connect it to yours now? [y/N] "
  read -r REPLY < /dev/tty || REPLY=""
  case "${REPLY}" in
    [yY] | [yY][eE][sS])
      # Pass the absolute path so GUI clients don't depend on PATH.
      # Releases before 0.10 have no `setup` command.
      if "${ESPAL_BIN}" setup --help >/dev/null 2>&1; then
        "${ESPAL_BIN}" setup --user --command "${ESPAL_BIN}" < /dev/tty || true
      else
        "${ESPAL_BIN}" mcp install --command "${ESPAL_BIN}" < /dev/tty || true
      fi
      ;;
    *)
      echo "Skipped. Connect it later with: espal setup"
      ;;
  esac
else
  echo "Connect it with: espal setup"
fi
