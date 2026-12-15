# Changelog · Oxide Deck

## [2.2.0] — 2026-12-15
### 🇧🇷 Português
- **Pipeline 4K Ultra-Rápido com Staging Inteligente:** quando a pasta final fica em outra unidade (ex.: SSD SATA/HDD), o download e o `[Merger]` rodam no drive rápido do sistema (NVMe com >= 20 GB livres) e transferem um arquivo por vez com barra e velocidade em `MB/s` ao vivo (`98% → 100%`), eliminando travamentos em lote.
- **Controle Adaptativo para Lotes 4K/2K:** limita streams `2160p/1440p/Best` a até 2 simultâneos e 4 fragmentos com `--socket-timeout 15` e `--buffer-size 64K` (mantendo MP3 e 1080p na concorrência máxima configurada).
- **Seletor e Porcentagem 4K Corrigidos:** ordenação por `-S "res,fps,proto:https,ext:mp4:m4a"` garante 4K/8K reais sem cair para 1080p, acumula bytes totais sem resetar ao iniciar o áudio (`0% → 95% → 97,5% → 100%`) e evita saltos prematuros em streams segmentados (`total_bytes = NA`).

### 🇺🇸 English
- **Smart NVMe Staging & Serialized Disk Save:** when saving to a secondary drive, video staging and FFmpeg `[Merger]` run on the system temp drive (NVMe when >= 20 GB free) and copy sequentially one file at a time with live `98% → 100%` MB/s progress.
- **Adaptive 4K/2K Batch Throttle Guard:** caps heavy `2160p/1440p/Best` streams to 2 concurrent workers and 4 fragments with `--socket-timeout 15` and `--buffer-size 64K`, preventing SSD write saturation and CDN stalls.
- **Accurate 4K Format Sort & Byte Telemetry:** `-S "res,fps,proto:https,ext:mp4:m4a"` keeps true 4K/8K resolutions intact, fixes segmented estimate overshoots, and preserves cumulative `video + audio` byte counters.

---

## [2.1.0] — 2026-12-15
- **Interface Bilíngue Instantânea (`PT-BR` / `English`):** seletor direto no cabeçalho e em Configurações.
- **Sincronização Web com Navegadores (Brave, Chrome, Firefox, Edge, Opera, Vivaldi):** ponte local `127.0.0.1` + extensão oficial MV3 (`Oxide Deck Sync`), leitor automático da pasta Downloads, colagem Netscape/JSON e janela integrada WebView2 com diagnóstico honesto de App-Bound Encryption (`DPAPI v20`).
- **Adaptação Universal CPU + GPU:** detecção automática de NVIDIA NVENC, AMD AMF, Intel QuickSync e fallback automático multi-core em qualquer computador (removido o rótulo fixo do cabeçalho).
- **Finalização MP3 mais rápida:** removidos subprocessos extras de miniatura e `ffprobe` redundante em faixas do YouTube.

---

## [2.0.0] — 2026-12-14
- **Dashboard Viva com Wallpaper Animado 60fps:** `<canvas>` volumétrico em 3 temas (`Oxide Aurora`, `Cyber Prism`, `Midnight Pulse`) + rolagem sincronizada (`sticky`) nas duas colunas + Radar de Espectro Ativo.
- **Downloads Ativos Fixos no Topo (`#1`):** fila ordenada em tempo real com busca textual e suporte a playlists de `2.500+` faixas.
- **Áudio Direto & Barra Única:** adição do modo **`M4A Nativo Direto (Zero Conversão)`** e unificação do **MP3 (`320` a `96 kbps`)** em uma única barra contínua `0% → 100%`.
- **Motor Wayback Machine + Anti-Confusão (`recovery.rs`):** recuperação estrita para vídeos deletados/indisponíveis com trava de versão (`Super Slowed` ≠ `Ultra Slowed` ≠ `Original` ≠ `Cover`/`Instrumental`) e tolerância de duração `±4s`.

---

## [1.0.0] — 2026-12-14
- Lançamento inicial em Rust + Tauri v2 + React 19: captura de vídeo único e playlists, corte exato de trechos (`--download-sections` + `--force-keyframes-at-cuts`), conversor local CPU/GPU e abertura nativa no Windows Explorer (`ShellExecuteW` + `SHOpenFolderAndSelectItems`).
