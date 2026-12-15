<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="Oxide Deck" width="96" height="96" />

# Oxide Deck

**Estúdio nativo para Windows focado em vídeos 4K/8K, playlists de 500+ músicas, corte exato de trechos, sincronização com conta YouTube e resgate via Wayback Machine.**<br/>
**Native Windows desktop studio for 4K/8K YouTube videos, 500+ track playlists, frame-accurate clip trimming, browser account sync, and Wayback Machine deleted-track recovery.**

[![Versão](https://img.shields.io/github/v/release/XAlefeX/oxide-deck?label=vers%C3%A3o&color=F4602C)](https://github.com/XAlefeX/oxide-deck/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/XAlefeX/oxide-deck/total?color=38BDF8)](https://github.com/XAlefeX/oxide-deck/releases)
[![Licença: MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-10B981.svg)](LICENSE)
[![Windows 10/11 x64](https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D6.svg)](#️-baixar-e-instalar)
[![Rust + Tauri v2](https://img.shields.io/badge/Rust-Tauri%20v2-F59E0B.svg)](https://v2.tauri.app/)

### [⬇️ Baixar a última versão / Download Latest Release](https://github.com/XAlefeX/oxide-deck/releases/latest)

[🇧🇷 Português (Brasil)](#-português-brasil) · [🇺🇸 English](#-english) · [📝 Changelog](CHANGELOG.md) · [🐛 Relatar bug](https://github.com/XAlefeX/oxide-deck/issues)

<img src="docs/screenshots/dashboard-pt.jpg" alt="Oxide Deck Dashboard em Português (PT-BR)" width="100%" />

</div>

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/dashboard-en.jpg" alt="Oxide Deck English Interface" /></td>
    <td width="50%"><img src="docs/screenshots/live-queue.png" alt="Fila ativa no topo, busca Wayback e barra única" /></td>
  </tr>
  <tr>
    <td align="center"><b>Interface Bilíngue (English / PT-BR)</b><br/><sub>Troca instantânea no topo entre Inglês e Português</sub></td>
    <td align="center"><b>Downloads Ativos no Topo + Barra Única</b><br/><sub>Streams em andamento fixos em #1 com Radar Wayback ativo</sub></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/browser-sync.png" alt="Sincronização com Navegadores do Sistema e Extensão Local" /></td>
    <td width="50%"><img src="docs/screenshots/settings.png" alt="Gaveta de Configurações do Estúdio" /></td>
  </tr>
  <tr>
    <td align="center"><b>Conta YouTube pelos Navegadores</b><br/><sub>Extensão local 1-clique para Brave/Chrome/Edge, Downloads ou Firefox</sub></td>
    <td align="center"><b>Configurações Avançadas (Ctrl+,)</b><br/><sub>Temas animados 60fps, concorrência paralela e CPU/GPU adaptável</sub></td>
  </tr>
</table>

---

## 🇧🇷 Português (Brasil)

> **Novo na v2.2.0:** pipeline 4K com staging automático em SSD NVMe + gravação sequencial sem travamentos, seletor de resolução real até 8K/4K 60fps HDR (`-S res,fps,proto:https,ext:mp4:m4a`), porcentagem acumulada correta em downloads grandes, interface bilíngue instantânea (`PT-BR` / `English`) e ponte local para sincronizar Brave/Chrome/Edge sem fechar o navegador. [Veja o histórico completo](CHANGELOG.md).

### O que é o Oxide Deck?

O **Oxide Deck** é um aplicativo desktop nativo em **Rust + Tauri v2** criado para baixar vídeos e músicas do YouTube sem propagandas, sem limites artificiais de tamanho de playlist e sem travar em filas gigantes de 500+ faixas ou vídeos 4K de múltiplos gigabytes.

É **100% gratuito e open-source (MIT)**, roda localmente no seu PC com execução silenciosa (nenhuma janela preta de console abre durante os processos) e guarda suas preferências apenas no disco local.

---

### ⬇️ Baixar e instalar

1. Acesse a **[página de Releases](https://github.com/XAlefeX/oxide-deck/releases/latest)** e baixe **`Oxide-Deck-v2.2.0-win-x64.zip`** (ou direto **`Oxide.Deck.exe`**).
2. Extraia para uma pasta sua (por exemplo, `C:\OxideDeck` ou `Documentos\OxideDeck`) e abra **`Oxide Deck.exe`**.
3. Caso apareça o aviso **"O Windows protegeu o computador" (SmartScreen)**, clique em **Mais informações → Executar assim mesmo**. O alerta aparece porque executáveis open-source independentes não possuem certificado pago; os hashes verificáveis estão em `SHA256SUMS.txt`.

| Requisito / Detalhe | Especificação |
|---|---|
| **Sistema operacional** | Windows 10 ou Windows 11 (64 bits) |
| **Motor de mídia** | Requer `yt-dlp` e `ffmpeg` / `ffprobe` instalados no sistema ou no `PATH` (detectados automaticamente no Winget, Python Scripts ou configurados em Configurações) |
| **Runtime JS** | `node` ou `deno` (usado pelo `yt-dlp-ejs` para resolver desafios modernos do YouTube sem HTTP 403) |
| **Dados do usuário** | `%APPDATA%\studio.oxidedeck.desktop` (`settings.json`, `jobs_history.json`, cookies locais e extensão gerada) |

---

### 📖 Como usar (passo a passo)

1. **Baixar um vídeo único ou cortar um trecho:**
   - Cole a URL do YouTube (`watch?v=`, `youtu.be/`, `shorts/`, `music.youtube.com`) no campo **Capturar vídeo ou playlist** e clique em **Analisar** (links colados iniciam a análise automaticamente).
   - Escolha **Vídeo Direto** (`Máxima disponível 8K/4K HDR` até `360p` em `MP4`, `MKV` ou `WebM`) ou **Música MP3 e Áudio**.
   - Quer só uma parte? Ative **Cortar parte específica**, ajuste o **Início** e **Fim** (ou use o botão automático de timestamp quando o link tiver `?t=...s`) e clique em **Baixar trecho**.
2. **Baixar uma playlist gigante (100, 500 ou 2.000+ itens):**
   - Cole o link da playlist (`playlist?list=...`). Se o link apontar para um vídeo dentro de uma playlist (`watch?v=...&list=...`), você pode alternar com 1 clique entre **Usar só o vídeo atual** e **Carregar playlist inteira**.
   - Use o filtro interno da playlist para buscar faixas, desmarcar itens específicos ou baixar tudo de uma vez criando subpasta automática numerada (`#001`, `#002`...).
3. **Acompanhar a fila:**
   - Os itens em **`BAIXANDO`** ou **`BUSCA WAYBACK`** ficam sempre fixados no **topo da lista (`#1`)** com medidor único contínuo, velocidade em `MB/s` e ETA em tempo real.
   - Ao concluir, clique em **▶ Reproduzir** ou **📂 Mostrar na pasta** direto no cartão da faixa.
4. **Converter vídeos já salvos no PC:**
   - Clique em **Arquivo local** no cabeçalho para converter MP4/MKV/WebM/MOV do computador em MP3, FLAC, M4A ou H.264 acelerado por GPU/CPU (também suporta corte por tempo).

---

### ✨ Todas as funções em detalhes

#### 🎬 Vídeos 4K/8K Diretos & Anti-Travamento
- **Resolução máxima real sem rebaixar:** ordenação inteligente (`-S "res,fps,proto:https,ext:mp4:m4a"`) que prioriza fluxos DASH `https` de alta velocidade (evitando manifests HLS `m3u8` lentos) mantendo `4K/8K 60fps HDR` intactos.
- **Staging inteligente em NVMe + gravação sequencial (`disk_io_sem`):** se sua pasta de destino estiver em outro disco (como um SSD SATA secundário ou HD mecânico), o Oxide Deck baixa e mescla no disco rápido do sistema (quando há `≥ 20 GB` livres no `TEMP`) e grava um arquivo finalizado por vez com barra ao vivo (`98% → 100%`), evitando que 5 vídeos de 1+ GB saturem o SSD e travem os downloads.
- **Controle automático para 4K:** lotes pesados (`Máxima`, `2160p`, `1440p`) limitam o paralelismo automaticamente a até `2` downloads pesados simultâneos e `4` fragmentos com `--socket-timeout 15` e `--buffer-size 64K`, enquanto músicas MP3 e vídeos 1080p mantêm até `10x` downloads ao mesmo tempo.
- **Telemetria acumulada fiel:** soma corretamente vídeo + áudio na mesma barra (`0% → 95%` vídeo, `95% → 97,5%` áudio, `97,8%` merge e `98% → 100%` gravação) sem zerar o tamanho total exibido quando entra o stream de áudio.

#### 🎵 Áudio Direto & MP3 em Barra Única
- **Por que existe `M4A Nativo Direto (Zero Conversão)`?** Os servidores do YouTube entregam áudio nativamente apenas em **AAC (`.m4a`)** e **Opus (`.webm`)** — não há `.mp3` bruto hospedado no YouTube.
  - **`M4A Nativo Direto`:** baixa o stream de áudio bruto original sem nenhuma conversão (`0%` de perda e salvamento instantâneo).
  - **`MP3 320 / 256 / V0 VBR / 192 / 128 kbps` & `FLAC Lossless`:** fluxo unificado em **uma única barra (`0% → 100%`)** com finalização multi-thread SIMD e capa ID3v2 + artista + nome da playlist embutidos.

#### ✂️ Corte Direto Preciso ao Segundo (`Trim`)
- Seletor interativo com slider duplo e campos `MM:SS` / `HH:MM:SS`, preservando tempos digitados antes mesmo de colar o link.
- Executa `--download-sections` aliado a `--force-keyframes-at-cuts` para recortar apenas o trecho escolhido com precisão de quadro sem baixar um vídeo inteiro de 1 hora sem necessidade.

#### 🔐 Conta YouTube & Sincronização com Navegadores
Para liberar músicas com restrição de idade (`+18`), vídeos privados da sua conta e proteção anti-bot:
- Clique em **Conta YouTube** no topo para escolher qualquer uma das 4 formas de conexão:
  1. **Extensão Oficial `Oxide Deck Sync` (`127.0.0.1`):** funciona com **Brave, Google Chrome e Microsoft Edge abertos**, sem pedir senha e contornando a criptografia App-Bound (`DPAPI v20`) do Windows 11. Basta clicar em **Abrir Pasta da Extensão**, arrastar para `brave://extensions` / `chrome://extensions` com *Modo do desenvolvedor* ativo e clicar no ícone da extensão.
  2. **Detecção automática na pasta Downloads:** exporte os cookies com a extensão *Get cookies.txt LOCALLY* e clique em **Detectar na pasta Downloads**.
  3. **Colar Cookies (`Ctrl+V`) ou `cookies.txt`:** aceita tanto formato **Netscape TSV** quanto **JSON** (Cookie-Editor) direto da área de transferência.
  4. **Firefox direto ou Login Integrado (`WebView2`):** o Firefox lê a sessão logada em 1 clique sem extensão adicional; também há janela embutida de login dentro do próprio app.

#### 🧭 Radar de Resgate Wayback Machine + Anti-Confusão (`recovery.rs`)
Acionado **estritamente** quando um vídeo ou faixa da playlist foi deletado, derrubado por copyright ou pertence a um canal encerrado:
1. **Busca espelho original arquivado:** tenta baixar primeiro a cópia exata arquivada no **Internet Archive / Wayback Machine** (`ytarchive:<ID>` e busca `archive.org`).
2. **Arqueologia Wayback CDX:** se o vídeo aparece como *"Vídeo sem título"* ou link morto no YouTube, consulta a API CDX histórica (`web.archive.org/cdx/search/cdx`) para extrair título original, canal e `lengthSeconds` do snapshot HTML arquivado.
3. **Busca de reupload com trava anti-confusão:** pesquisa reuploads verificando obrigatoriamente:
   - **Assinatura de versão idêntica:** diferencia `Super Slowed`, `Ultra Slowed`, `Slowed`, `Reverb`, `Sped Up`, `Instrumental`, `Acoustic`, `Live`, `Cover`, `Remix` e `Mashup` — jamais substitui uma faixa `Super Slowed` pela normal ou por cover.
   - **Trava de duração (`±4s`)** e similaridade mínima de tokens (`>= 78%`). Se não houver certeza ou o título jamais tiver sido arquivado na internet, recusa chutar para não misturar músicas erradas na sua pasta.
- Na barra da fila, o botão **`Resgatar N falhas`** reprocessa todas as pendências em lote.

#### 🎨 Dashboard Viva & Adaptação Universal de Hardware
- **Fundo animado a 60fps:** wallpaper de estúdio + `<canvas>` com ondas volumétricas e partículas reativas à atividade da fila em 3 temas (**Oxide Aurora**, **Cyber Prism**, **Midnight Pulse**), com painéis translúcidos e rolagem `sticky` nas duas colunas.
- **Hardware adaptável a qualquer PC:** detecta automaticamente **NVIDIA NVENC**, **AMD AMF**, **Intel QuickSync** ou executa em **CPU Multi-Thread SIMD**, com fallback transparente se um encoder falhar.
- **Interface bilíngue instantânea (`PT-BR` | `EN`):** botão dedicado no cabeçalho que traduz todo o aplicativo sem reiniciar.

---

### 🧠 Como funciona por dentro

- **Backend (`src-tauri/src/`):** **Rust** + **Tauri v2** + **Tokio**, com semáforos assíncronos, `CancellationToken` por job, `CREATE_NO_WINDOW` em todos os subprocessos Windows e chamadas Win32 nativas (`ShellExecuteW`, `SHOpenFolderAndSelectItems`, `GetDiskFreeSpaceExW`).
  - `engine.rs`: escalonador FIFO, controle de fila 4K, parser de progresso multi-stream e copy sequencial com telemetria.
  - `inspector.rs`: detecção híbrida vídeo vs playlist ilimitada (`--flat-playlist -J`) e preservação de itens indisponíveis para resgate.
  - `auth.rs`: ponte loopback segura em `127.0.0.1` com token `X-Oxide-Token`, gerador da extensão Chromium MV3, scanner da pasta Downloads, parser Netscape/JSON e janela WebView2.
  - `recovery.rs`: cascata `ytarchive` → `archive.org` → Wayback CDX → busca validada por assinatura de versão e duração.
  - `toolchain.rs`: detecção universal CPU/GPU (NVIDIA/AMD/Intel/CPU), localização de binários e abertura no Explorer.
- **Frontend (`src/`):** **React 19** + **TypeScript 5.7** + **Vite 6** + **Lucide Icons**, com animações via compositor GPU (`transform: scaleX`).

### 🔧 Como compilar do zero

```powershell
# 1. Instalar dependências do frontend
npm install

# 2. Rodar testes unitários em Rust (12 testes integrados)
cd src-tauri
cargo test --lib
cd ..

# 3. Compilar executável final (--release com LTO + Strip)
npx tauri build --no-bundle
```

*(Observação para usuários MinGW GNU no Windows: se a pasta do projeto tiver espaços no caminho, configure `target-dir` sem espaços em `.cargo/config.toml` local para evitar falha do `windres.exe`.)*

---

## 🇺🇸 English

> **New in v2.2.0:** smart NVMe temp staging + serialized disk writer (`98% → 100%` live MB/s), true 4K/8K format sorting (`-S res,fps,proto:https,ext:mp4:m4a`) with cumulative byte accuracy, instant bilingual switcher (`PT-BR` / `EN`), and an open-browser Companion Extension bridge for Windows 11 Brave/Chrome/Edge sessions. [See full changelog](CHANGELOG.md).

### What is Oxide Deck?

**Oxide Deck** is a native Windows desktop media studio built from scratch in **Rust + Tauri v2 + React 19**. It is engineered to handle single 4K/8K HDR videos, frame-accurate section cuts, massive 500–2,500+ track playlists without stalling, browser-authenticated age-restricted videos, and automated recovery for deleted links via the Wayback Machine.

It is **free, open-source (MIT)**, runs 100% locally with zero telemetry and zero console popups (`CREATE_NO_WINDOW`).

---

### ⬇️ Download & Install

1. Open the **[latest release](https://github.com/XAlefeX/oxide-deck/releases/latest)** and download **`Oxide-Deck-v2.2.0-win-x64.zip`** (or standalone **`Oxide.Deck.exe`**).
2. Extract to a folder such as `C:\OxideDeck` and run **`Oxide Deck.exe`**.
3. If **Windows SmartScreen** shows *"Windows protected your PC"*, click **More info → Run anyway** (standard warning for unsigned independent open-source executables; verify integrity against `SHA256SUMS.txt`).

| Requirement / Info | Details |
|---|---|
| **OS** | Windows 10 or Windows 11 (64-bit) |
| **Media toolchain** | `yt-dlp`, `ffmpeg`, `ffprobe` on `PATH` / Winget / Python Scripts (or custom paths in Settings) |
| **JS challenge solver** | `node` or `deno` (with `yt-dlp-ejs` for YouTube signature extraction) |
| **App data** | `%APPDATA%\studio.oxidedeck.desktop` |

---

### 📖 Usage Guide

1. **Single Video & Exact Clip Trimming:**
   - Paste any YouTube link (`watch?v=`, `youtu.be/`, `shorts/`, `music.youtube.com`) into the capture input and click **Analyze** (or paste directly to auto-inspect).
   - Pick **Direct Video** (`Highest Available 8K/4K HDR` down to `360p` in `MP4`, `MKV`, or `WebM`) or **MP3 Music & Audio**.
   - Toggle **Trim specific section**, enter `MM:SS` / `HH:MM:SS` start & end timestamps (or click the link timestamp pill), and hit download.
2. **Large Playlists (500–2,500+ tracks):**
   - Paste any `playlist?list=...` URL or switch between single video and full playlist when pasting a hybrid `?v=...&list=...` link.
   - Filter tracks by keyword, check/uncheck items, and let Oxide Deck organize them into numbered playlist subfolders (`#001`, `#002`...).
3. **Managing the Queue:**
   - Active **`DOWNLOADING`** and **`WAYBACK SEARCH`** cards always stay **pinned at `#1` at the top** above queued and completed items.
   - Completed items provide 1-click **Play** and **Show in folder** (native Win32 `ShellExecuteW` + `SHOpenFolderAndSelectItems`).
4. **Local File Converter:**
   - Use **Local file** in the header to convert existing PC videos to MP3, FLAC, M4A, or H.264 MP4/MKV using GPU/CPU acceleration (trim bounds also supported).

---

### ✨ Detailed Feature Breakdown

#### 🎬 True 4K/8K Video Pipeline & Zero-Stall Batching
- **True Max Resolution:** uses `-S "res,fps,proto:https,ext:mp4:m4a"` so 4K VP9/AV1 videos are never silently downgraded to 1080p MP4 while still preferring fast `https` DASH streams over slower HLS `m3u8` manifests.
- **Smart NVMe Staging + Serialized Final Writes:** when saving to a secondary SATA SSD/HDD, Oxide Deck downloads and runs FFmpeg `[Merger]` on the fast OS temp drive (when ≥ 20 GB free) and writes one finished file at a time with live `98% → 100%` MB/s progress, avoiding write-cache saturation on multi-GB playlists.
- **Adaptive Concurrency:** automatically caps heavy `Best`/`2160p`/`1440p` simultaneous streams to 2 workers / 4 fragments with `--socket-timeout 15` and `--buffer-size 64K`, while keeping MP3 and 1080p downloads at up to `10x` concurrency.
- **Accurate Cumulative Progress:** tracks video (`0% → 95%`), audio (`95% → 97.5%`), merge (`97.8%`), and cross-drive write (`98% → 100%`) without resetting total file size when audio begins.

#### 🎵 Direct Audio vs. Unified Single-Bar MP3
- YouTube CDNs serve native audio exclusively as **AAC (`.m4a`)** or **Opus (`.webm`)** — never raw `.mp3`.
  - **Direct Native M4A:** downloads the untouched CDN audio stream with zero re-encoding.
  - **MP3 (`320` to `96 kbps`) & `FLAC Lossless`:** merges download and multi-core SIMD encoding + ID3v2 cover/artist/album embedding into **one continuous `0% → 100%` bar**.

#### 🔐 Open-Browser YouTube Account Sync
Unlock age-restricted (`+18`), private playlists, and bot-checked links cleanly:
- **Oxide Deck Sync Companion Extension (`127.0.0.1`):** works while **Brave, Chrome, and Edge stay open** on Windows 11 (solving Chromium App-Bound Encryption `v20` without ever reading disk cookies or asking for your password). Click **Open Extension Folder**, drag into `brave://extensions` / `chrome://extensions` with Developer Mode on, and click the toolbar icon.
- **Auto-Detect Downloads + Clipboard Paste:** one-click import from `Downloads\*cookie*.txt` (*Get cookies.txt LOCALLY*) or paste Netscape TSV / JSON cookies (`Ctrl+V`).
- **Firefox Direct & Embedded Window (`WebView2`):** 1-click direct read on Firefox or in-app browser login.

#### 🧭 Wayback Machine & Strict Reupload Recovery (`recovery.rs`)
Triggered **strictly** when an original link is deleted, copyright-removed, or its channel terminated:
1. Tries direct archived streams via `ytarchive:<ID>` and `archive.org`.
2. Queries **Wayback Machine CDX** (`web.archive.org/cdx/search/cdx`) + archived HTML metadata (`title`, `author`, `lengthSeconds`) for dead/untitled playlist entries.
3. Searches reuploads with **Anti-Confusion Version Lock** (`Super Slowed` ≠ `Ultra Slowed` ≠ `Original` ≠ `Cover`/`Instrumental`), **`±4s` duration lock**, and **`>= 78%` token match**—refusing to guess if no verified match exists.

#### 🎨 Living 60fps Dashboard & Universal Hardware Adaptation
- Real-time `<canvas>` volumetric aurora & queue-reactive particles (`Oxide Aurora`, `Cyber Prism`, `Midnight Pulse`), frosted glass panels, sticky dual-column scroll, and instant **PT-BR | EN** language switching.
- Auto-adapts to **NVIDIA NVENC**, **AMD AMF**, **Intel QuickSync**, or **Multi-Core CPU** with transparent CPU fallback.

---

### 🔧 Build from Source

```powershell
npm install
cd src-tauri
cargo test --lib
cd ..
npx tauri build --no-bundle
```

---

### 📄 License

Licensed under the [MIT License](LICENSE). Built with [Rust](https://www.rust-lang.org/), [Tauri v2](https://v2.tauri.app/), [React](https://react.dev/), [yt-dlp](https://github.com/yt-dlp/yt-dlp), and [FFmpeg](https://ffmpeg.org/).
