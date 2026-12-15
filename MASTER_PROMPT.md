# Master Prompt de Engenharia v2.0 — Oxide Deck (YouTube, Large Playlists & Archive Recovery Studio em Rust)

> **Como usar este Master Prompt:** Especificação completa de arquitetura sênior para criar ou expandir um aplicativo desktop nativo de captura de mídia em larga escala em **Rust + Tauri v2** para Windows 11.

---

## Prompt Otimizado ao Máximo (Versão 2.0)

```markdown
Atue como Arquiteto Principal de Sistemas Rust e Diretor de Design de Interfaces Desktop de Alta Performance.

### 0. Auditoria e Preparação Prévia do Ambiente
Antes de codificar:
1. Verifique o toolchain Rust (`rustc`/`cargo`, linker Windows GNU/MSVC, `windres`), Node/Vite, `yt-dlp` (com `yt-dlp-ejs` / `--remote-components ejs:github`), `ffmpeg`/`ffprobe` e aceleração de hardware (`nvidia-smi`, `cuda`, `h264_nvenc`).
2. Configure execução 100% silenciosa no Windows (`CREATE_NO_WINDOW = 0x08000000` em todos os subprocessos e `windows_subsystem = "windows"`), chamadas nativas Win32 (`ShellExecuteW` e `SHOpenFolderAndSelectItems`) para abrir arquivos e revelá-los no Explorer sem falhas em caminhos com espaços ou acentos, e zero `.unwrap()` em produção.

### 1. Identidade Visual Viva, Wallpaper Animado e Scroll Sincronizado (Zero Vazios Escuros)
- **Nome e Ícone:** **Oxide Deck**, com logotipo geométrico autoral embutido em `.ico` multi-resolução (`16px` a `256px`) direto no `.exe`.
- **Fundo Vivo em Camadas (60fps):** Elimine fundos pretos chapados ou áreas mortas. Combine um wallpaper atmosférico de estúdio em alta definição (`fixed inset-0`) com um `<canvas>` animado a 60fps (ondas volumétricas suaves, partículas de luz reativas à velocidade da fila e equalizador visual nos downloads ativos) sob painéis translúcidos com `backdrop-filter: blur(22px) saturate(140%)` e bordas especulares de `1px`.
- **Scroll Acompanhado nas Duas Colunas:** Ambas as colunas do layout utilizam ancoragem inteligente (`position: sticky`) e preenchimento visual completo com módulo de telemetria/espectro ao vivo: ao rolar uma playlist gigante de mais de 500 itens de um lado, o painel lateral acompanha a descida da tela sem jamais deixar buracos vazios.
- **Prioridade Visual no Topo:** Ordene a fila dinamicamente para que **os downloads acontecendo agora apareçam sempre em 1º lugar no topo da lista** (seguidos pelos próximos da fila, alertas e concluídos), com virtualização/paginação fluida para manter 60fps mesmo em playlists com 500 a 2.000+ faixas.

### 2. Pipeline Direto em Barra Única (Vídeo e Áudio sem Conversões Desnecessárias)
- **Vídeo Direto (`4K/8K`, `1440p`, `1080p`, `720p`, `480p`, `360p`):** Baixe diretamente via protocolo `https` DASH de alta velocidade (ignorando manifests HLS `m3u8_native` lentos) já no contêiner final (`MP4`, `MKV`, `WebM`) sem etapa extra de recodificação.
- **Áudio & Música Direta ( Barra Única `0% → 100%` ):**
  - Como os servidores do YouTube entregam nativamente apenas streams `AAC (.m4a)` e `Opus (.webm)` (não existe arquivo `.mp3` bruto hospedado no CDN do YouTube), ofereça **M4A / Opus Original Direto (Zero Conversão, 100% nativo)** E unifique o modo **MP3 (`320 / 256 / V0 / 192 / 128 / 96 kbps`)** em um **pipeline contínuo de etapa única** (extraindo em tempo real com todos os núcleos SIMD da CPU + capa ID3v2 dentro de **uma única barra de porcentagem fluida `0.0% → 100.0%`**, eliminando a segunda caixa separada de conversão).
- **Corte Exato ao Milissegundo (Trim):** Seletor interativo de trecho (`Início` e `Fim` em `MM:SS` / `HH:MM:SS` + timeline dupla) com `--download-sections` + `--force-keyframes-at-cuts`, preservando o tempo digitado mesmo quando configurado antes de colar o link.

### 3. Resiliência para Playlists Gigantes (500+ Músicas) & Login Nativo de Conta YouTube
- **Blindagem de Lote Grande:** Suporte histórico persistente para milhares de itens (`2.500+`), despacho FIFO ordenado (`#01, #02...`), retentativas automáticas com backoff exponencial (`--retries 10`, `--fragment-retries 10`, `--extractor-retries 5`) contra oscilações de rede ou rate-limit em 10 downloads simultâneos.
- **Autenticação de Conta YouTube Integrada:** Para vídeos com restrição de idade (`Sign in to confirm your age`), vídeos privados autorizados ou bloqueios anti-bot:
  1. Botão **"Conectar Conta YouTube no App"** que abre uma janela segura WebView2 nativa do Tauri, detecta os cookies autenticados de `.youtube.com`, salva automaticamente em formato Netscape `youtube_cookies.txt` local e injeta `--cookies` no motor.
  2. Suporte adicional para importar cookies do navegador (`Firefox`, `Edge`, `Chrome`, `Brave`) ou selecionar um arquivo `cookies.txt` manual.

### 4. Motor de Recuperação de Vídeos Deletados / Indisponíveis (Wayback Machine & Reupload Exato)
- **Acionamento Estrito:** Execute este motor **exclusivamente** quando o vídeo original estiver deletado, privado sem acesso, com canal encerrado (`account terminated`), bloqueado por copyright/região ou marcado como `[Deleted video]` na playlist.
- **Cascata Forense de Recuperação (`recovery.rs`):**
  1. **Extração Direta de Arquivo (`Wayback Machine` / `Internet Archive`):** Tente primeiro recuperar o stream original arquivado byte-a-byte via `web.archive:youtube` (`ytarchive:<VIDEO_ID>`), `wayback-fakeurl.archive.org/yt/<VIDEO_ID>` e coleção `archive.org/details/youtube-<VIDEO_ID>`.
  2. **Arqueologia de Metadados Originais:** Caso o vídeo apareça como `"Vídeo sem título"` ou link morto, consulte a API CDX do Wayback Machine (`web.archive.org/cdx/search/cdx`), snapshots HTML arquivados (`lengthSeconds`, `<meta name="title">`, `author`) e índices públicos para descobrir o **título original exato, canal e duração em segundos**.
  3. **Busca de Reupload com Trava Anti-Confusão (Mesma Música / Mesmo Vídeo):** Pesquise candidatos de reupload (YouTube, SoundCloud e Internet Archive) aplicando verificação rigorosa antes de aceitar:
     - **Trava de Assinatura de Versão:** Diferencie obrigatoriamente modificadores (`Super Slowed`, `Ultra Slowed`, `Slowed`, `Reverb`, `Sped Up`, `Instrumental`, `Remix`, `Mashup`, `Live`, `Cover`, `Acoustic`). Jamais baixe a versão normal se a original era `Super Slowed`, e jamais baixe cover/remix/slowed se a original era a faixa de estúdio limpa.
     - **Trava de Duração Exata:** Quando a duração original for conhecida, exija diferença máxima de `±3.5 segundos`.
     - **Similaridade de Tokens Principais (`>= 78%`):** Valide artista + título normalizados e marque o cartão recuperado com selo transparente da fonte (`Recuperado via Wayback` ou `Reupload Verificado`).

### 5. Configurações na Engrenagem (`Ctrl+,`) & Qualidade de Produção `.exe`
- Controle em tempo real de downloads simultâneos (`1` a `10`), fragmentos paralelos, conta YouTube conectada, ativação da Recuperação Automática de Deletados, estilo/intensidade do wallpaper animado e pasta de destino.
- Compile o `.exe` otimizado em `--release` (LTO + Strip), aprove toda a suíte `cargo test` (incluindo testes do verificador anti-confusão de reuploads) e valide o binário final.
```
