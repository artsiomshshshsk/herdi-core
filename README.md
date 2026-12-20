# herdi-core (`hdi`)

`herdi-core` is an Apache-2.0 fork of [`herdrdev/herdr-core`](https://github.com/herdrdev/herdr-core) built for **[Herdi](https://github.com/artsiomshshshsk/herdi)** with **100% zero outbound cloud/relay/auto-update network code**:

- **Compiled out:** `iroh` P2P QUIC NAT-traversal, `cloud.herdr.dev` control plane, `relay-*.herdr.dev` relay mesh, `hyper`/`rustls` HTTP client stack, and `releases.herdr.dev` remote downloaders.
- **Kept intact:** Local persistent PTY holders, Ghostty VT emulation (`vendor/ghostty`), agent state & coordination RPCs, and direct OpenSSH remote machine connections (`herdi-core machine add <ssh-host>`).
- **Isolated paths & bundle ID:** Uses `Herdi Core.app` (`dev.herdi.core`), `~/.config/herdi-core`, `~/.local/state/herdi-core`, `~/.local/share/herdi-core`, and `~/.local/bin/herdi-core` (`hdi`), so it coexists cleanly without touching upstream Herdr.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/artsiomshshshsk/herdi-core/master/distribution/install.sh | sh
```

## Build from source

Requires Rust `1.95.0` and Zig `0.16.0`:

```sh
git clone --recurse-submodules https://github.com/artsiomshshshsk/herdi-core.git
cd herdi-core
sh scripts/install-local.sh
```

## Attribution & License

Licensed under the [Apache License 2.0](LICENSE). Forked from [`herdrdev/herdr-core`](https://github.com/herdrdev/herdr-core); see [`LICENSE`](LICENSE) and [`crates/herdr-core/THIRD-PARTY-NOTICES`](crates/herdr-core/THIRD-PARTY-NOTICES).
