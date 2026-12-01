#!/bin/sh
# Instala o BrickBot a partir dos releases do GitHub:
#
#   curl -fsSL https://raw.githubusercontent.com/Gabrielfernandes7/brickbot/main/install.sh | sh
#
# Variáveis opcionais:
#   BRICKBOT_VERSION      versão a instalar, ex.: v0.2.0 (padrão: o último release)
#   BRICKBOT_INSTALL_DIR  pasta do binário (padrão: ~/.local/bin)
#
# Desinstalar (o mesmo que `brickbot uninstall --yes`; `--purge` apaga também as pastas .brickbot/ dos projetos):
#   curl -fsSL https://raw.githubusercontent.com/Gabrielfernandes7/brickbot/main/install.sh | sh -s -- --uninstall
#
# O contrato com o release é o de src/app/update.rs: brickbot-<target>.tar.gz e SHA256SUMS.
# Tudo fica dentro de main, chamada na última linha: um download cortado no meio não roda nada.

set -eu

REPO="Gabrielfernandes7/brickbot"

say() { printf '%s\n' "$*"; }
fail() { printf 'brickbot: %s\n' "$*" >&2; exit 1; }

detect_target() {
  os=$(uname -s)
  arch=$(uname -m)
  # Num Mac com Apple Silicon, um terminal sob Rosetta diz x86_64: o binário nativo é melhor.
  if [ "$os" = "Darwin" ] && [ "$arch" = "x86_64" ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || echo 0)" = "1" ]; then
    arch=arm64
  fi
  case "$os/$arch" in
    Darwin/arm64 | Darwin/aarch64) echo aarch64-apple-darwin ;;
    Darwin/x86_64) echo x86_64-apple-darwin ;;
    Linux/x86_64 | Linux/amd64) echo x86_64-unknown-linux-gnu ;;
    Linux/aarch64 | Linux/arm64) echo aarch64-unknown-linux-gnu ;;
    *) fail "não há binário pronto para $os $arch. Com Rust instalado: cargo install --git https://github.com/$REPO" ;;
  esac
}

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d' ' -f1
  else
    fail "preciso de sha256sum ou shasum para conferir o download"
  fi
}

uninstall() {
  dir="${BRICKBOT_INSTALL_DIR:-$HOME/.local/bin}"
  config="${XDG_CONFIG_HOME:-$HOME/.config}/brickbot"
  purge=0
  [ "${1:-}" = "--purge" ] && purge=1
  # As pastas .brickbot/ dos projetos estão anotadas em $config/projects; lê antes de apagar o estado global.
  # Só apaga um diretório de verdade com esse nome (nunca um link), e só com --purge.
  if [ -f "$config/projects" ]; then
    while IFS= read -r p; do
      case "$p" in /*) ;; *) continue ;; esac
      d="$p/.brickbot"
      if [ -d "$d" ] && [ ! -L "$d" ]; then
        if [ "$purge" = 1 ]; then rm -rf "$d" && say "apagado: $d"; else say "fica: $d (use --purge para apagar)"; fi
      fi
    done < "$config/projects"
  fi
  [ -f "$dir/brickbot" ] && rm -f "$dir/brickbot" && say "apagado: $dir/brickbot"
  for f in "$dir/.brickbot.install" "$dir/.brickbot.update"; do
    [ -e "$f" ] && rm -f "$f" && say "apagado: $f"
  done
  [ -d "$config" ] && rm -rf "$config" && say "apagado: $config"
  say "o AGENTS.md e o código dos seus projetos não são tocados."
  say "brickbot desinstalado."
}

main() {
  if [ "${1:-}" = "--uninstall" ]; then
    shift
    uninstall "$@"
    return
  fi
  command -v curl >/dev/null 2>&1 || fail "preciso do curl"
  command -v tar >/dev/null 2>&1 || fail "preciso do tar"

  target=$(detect_target)
  asset="brickbot-$target.tar.gz"
  version="${BRICKBOT_VERSION:-latest}"
  if [ -n "${BRICKBOT_DOWNLOAD_BASE:-}" ]; then
    # Só para testar um release falso (ex.: file:///tmp/release).
    base="$BRICKBOT_DOWNLOAD_BASE"
  elif [ "$version" = "latest" ]; then
    base="https://github.com/$REPO/releases/latest/download"
  else
    base="https://github.com/$REPO/releases/download/$version"
  fi
  dir="${BRICKBOT_INSTALL_DIR:-$HOME/.local/bin}"

  tmp=$(mktemp -d "${TMPDIR:-/tmp}/brickbot-install.XXXXXX")
  trap 'rm -rf "$tmp"' EXIT INT TERM

  say "baixando $asset ($version)..."
  curl -fsSL "$base/$asset" -o "$tmp/$asset" || fail "não consegui baixar $base/$asset"
  curl -fsSL "$base/SHA256SUMS" -o "$tmp/SHA256SUMS" || fail "não consegui baixar $base/SHA256SUMS"

  expected=$(awk -v f="$asset" '{ n = $2; sub(/^\*/, "", n); if (n == f) print $1 }' "$tmp/SHA256SUMS")
  [ -n "$expected" ] || fail "SHA256SUMS não tem $asset"
  actual=$(sha256 "$tmp/$asset")
  [ "$expected" = "$actual" ] || fail "soma de $asset não confere (esperada $expected, obtida $actual). Nada foi instalado."

  tar -xzf "$tmp/$asset" -C "$tmp"
  [ -f "$tmp/brickbot" ] || fail "$asset não tem o binário brickbot"
  mkdir -p "$dir"
  # Copia para a mesma pasta e troca com mv: atômico, e um brickbot aberto continua funcionando.
  cp "$tmp/brickbot" "$dir/.brickbot.install"
  chmod 755 "$dir/.brickbot.install"
  mv -f "$dir/.brickbot.install" "$dir/brickbot"

  say "instalado: $dir/brickbot ($("$dir/brickbot" --version))"

  case ":$PATH:" in
    *":$dir:"*) ;;
    *)
      say ""
      say "$dir não está no PATH. Acrescente ao seu ~/.zshrc ou ~/.bashrc:"
      say "  export PATH=\"$dir:\$PATH\""
      ;;
  esac

  # O BrickBot conversa com um modelo local pelo Ollama. O instalador só avisa; não instala nada além dele mesmo.
  if ! command -v ollama >/dev/null 2>&1; then
    say ""
    say "o BrickBot usa modelos locais pelo Ollama, que não está instalado: https://ollama.com/download"
  elif ! curl -fsS -m 2 http://localhost:11434/api/tags >/dev/null 2>&1; then
    say ""
    say "o Ollama está instalado, mas não respondeu em localhost:11434. Abra o app ou rode: ollama serve"
  fi

  say ""
  say "pronto. Numa pasta de projeto, rode: brickbot"
}

main "$@"
