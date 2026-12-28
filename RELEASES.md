# Remote Access Manager — Notas de Lançamento (Releases)

Histórico oficial de versões do **Remote Access Manager** para **Linux** (`.rpm` / `.deb`) e **Windows** (`.exe` / `Setup.exe`), pronto para publicação no GitHub Releases.

---

## v0.2.10 — Importação de Arquivos `.rdp` do Windows

### Novidades
- **Importador nativo de arquivos `.rdp` (Microsoft Remote Desktop / Windows)**:
  - Suporta arquivos `.rdp` em **UTF-16LE**, **UTF-16BE** e **UTF-8** (incluindo arquivos gerados diretamente pelo `mstsc.exe`, como `Default.rdp`).
  - Extrai `full address` (ou `alternate full address`), `server port` (decimal ou hexadecimal), `username`/`domain` (incluindo formato `DOMINIO\usuario`), resolução (`desktopwidth`/`desktopheight`), tela cheia (`screen mode id`), área de transferência (`redirectclipboard`), resolução dinâmica e notas com metadados (`gatewayhostname`, `alternate shell`, `drivestoredirect`).
  - Detecta e contabiliza senhas protegidas por DPAPI (`password 51:b:`), mantendo-as em branco por segurança.
  - **Seleção de múltiplos arquivos** no diálogo de importação (`.rdp`, `.rdm`, `.rdg`, `.xml`, `.csv`, `.json`).

### Instalação
- **Fedora / RHEL (`.rpm`)**:
  ```bash
  sudo dnf install ./dist/remote-access-manager-0.2.10-1.*.rpm
  ```
- **Debian / Ubuntu (`.deb`)**:
  ```bash
  sudo apt install ./dist/remote-access-manager_0.2.10_amd64.deb
  ```
- **Windows**: Execute `RemoteAccessManager-0.2.10-Setup.exe` (instalador) ou `remote-access-manager.exe` (portátil).

---

## v0.2.9 — Release de Validação do Auto-Update

### Novidades
- Release de validação do fluxo completo de **Auto-Update** via GitHub Releases (`v0.2.8` → `v0.2.9`):
  - Detecção automática de nova versão, verificação de integridade **SHA-256**, download e instalação guiada (Linux `pkexec` `.rpm`/`.deb` e Windows NSIS silencioso/portátil) com reinício automático.

### Instalação
- **Fedora / RHEL (`.rpm`)**:
  ```bash
  sudo dnf install ./dist/remote-access-manager-0.2.9-1.*.rpm
  ```
- **Debian / Ubuntu (`.deb`)**:
  ```bash
  sudo apt install ./dist/remote-access-manager_0.2.9_amd64.deb
  ```
- **Windows**: Execute `RemoteAccessManager-0.2.9-Setup.exe` (instalador) ou `remote-access-manager.exe` (portátil).

---

## v0.2.8 — Suporte a Certificados TLS do Sistema no Auto-Update

### Correções e Melhorias
- **Compatibilidade com firewalls/proxies SSL corporativos (ex.: Fortinet / FortiGate)**:
  - Habilitado `rustls-tls-native-roots` junto com `rustls-tls-webpki-roots` no cliente HTTP (`reqwest`), permitindo que o auto-update e a sincronização com o Google Drive confiem tanto nos certificados raiz do sistema operacional (Linux e Windows) quanto nos certificados Mozilla embutidos.
- **Diagnóstico de erro aprimorado**:
  - A verificação e aplicação de atualizações agora exibem a cadeia completa da causa do erro (`{e:#}`) caso ocorra alguma falha de rede ou TLS.
- **Contraste na barra de status**:
  - Mensagens de erro com imagem de plano de fundo ativa agora utilizam texto branco de alto contraste sobre o fundo vermelho.

### Instalação
- **Fedora / RHEL (`.rpm`)**:
  ```bash
  sudo dnf install ./dist/remote-access-manager-0.2.8-1.*.rpm
  ```
- **Debian / Ubuntu (`.deb`)**:
  ```bash
  sudo apt install ./dist/remote-access-manager_0.2.8_amd64.deb
  ```
- **Windows**: Execute `RemoteAccessManager-0.2.8-Setup.exe` (instalador) ou `remote-access-manager.exe` (portátil).

---

## v0.2.7 — Auto-Update via GitHub Releases

### Novidades
- **Auto-Update integrado ao GitHub Releases (`github.com/kassi0/RDM/releases`)**:
  - Verificação automática e silenciosa ao iniciar (configurável) + botão **Verificar Atualizações Agora** em **Configurações → Atualizações Automáticas**.
  - Banner discreto no topo da área de trabalho quando há nova versão disponível (com ações **Atualizar Agora**, **Ver no GitHub ↗** e **Depois**), além da opção de **Ignorar esta versão**.
  - Verificação de integridade **SHA-256** automática quando `SHA256SUMS.txt` está anexado à release, exigindo **HTTPS**.
  - **Linux**: download e instalação guiada via `pkexec` (`dnf install -y` / `rpm -Uvh` para `.rpm`, `apt-get install -y` / `dpkg -i` para `.deb`), liberando a trava de instância única e reiniciando o aplicativo automaticamente.
  - **Windows**: suporte tanto ao instalador NSIS (`Setup.exe /S` com elevação UAC, espera de encerramento e relançamento automático) quanto ao executável portátil (`remote-access-manager.exe` com substituição segura e limpeza de `.old`).
- **Automação de Releases no GitHub Actions**:
  - O workflow `.github/workflows/release.yml` agora compila `.rpm`, `.deb`, `.exe` e `Setup.exe`, gera `SHA256SUMS.txt` e publica automaticamente a GitHub Release ao enviar uma tag (`v0.2.7` ou `0.2.7`).

### Instalação
- **Fedora / RHEL (`.rpm`)**:
  ```bash
  sudo dnf install ./dist/remote-access-manager-0.2.7-1.*.rpm
  ```
- **Debian / Ubuntu (`.deb`)**:
  ```bash
  sudo apt install ./dist/remote-access-manager_0.2.7_amd64.deb
  ```
- **Windows**: Execute `RemoteAccessManager-0.2.7-Setup.exe` (instalador) ou `remote-access-manager.exe` (portátil).

---

## v0.2.6 — Ajuda Google OAuth na Interface & Credenciais OAuth Atualizadas

### Novidades
- **Ajuda interativa Google OAuth na interface**:
  - Adicionado guia passo a passo (**? Como criar Client ID e Secret**) com botão direto para o Google Cloud Console na **Tela de Bloqueio** (botão **Configurar OAuth** sempre disponível) e em **Configurações → Google Drive & Conta Gmail**.
- **Credenciais Google OAuth rotacionadas no Build**:
  - Pacotes recompilados embutindo a nova chave OAuth válida em tempo de compilação (sem hardcode no código-fonte), corrigindo o erro `401 invalid_client` causado pela revogação da chave anterior.

### Instalação
- **Fedora / RHEL (`.rpm`)**:
  ```bash
  sudo dnf install ./dist/remote-access-manager-0.2.6-1.*.rpm
  ```
- **Debian / Ubuntu (`.deb`)**:
  ```bash
  sudo apt install ./dist/remote-access-manager_0.2.6_amd64.deb
  ```
- **Windows**: Execute `RemoteAccessManager-0.2.6-Setup.exe` (instalador) ou `remote-access-manager.exe` (portátil).

---

## v0.2.5 — Instância Única & Google OAuth Injetado no Build

### Novidades
- **Proteção contra Múltiplas Instâncias (ciente do Systray)**:
  - O aplicativo adquire uma trava exclusiva do sistema operacional (`remote-access-manager.lock` via trava nativa de arquivo no Linux e Windows) durante toda a execução — incluindo quando minimizado para a bandeja do sistema (**Systray**).
  - Ao tentar abrir o programa novamente quando já existe uma instância em execução, a nova instância exibe um aviso nativo (*"Já existe uma instância do Remote Access Manager em execução. Verifique a bandeja do sistema (Systray) ou a barra de tarefas."*) e é encerrada sem duplicar processos.
- **Google OAuth Injetado em Tempo de Compilação (Sem Credenciais Hardcoded no Código-Fonte)**:
  - Removidas todas as credenciais literais de Google OAuth do código-fonte (`src/config.rs`).
  - O `build.rs` resolve `RUSTRDM_GOOGLE_CLIENT_ID` e `RUSTRDM_GOOGLE_CLIENT_SECRET` em tempo de compilação por variáveis de ambiente (ou Secrets do GitHub Actions), arquivo indicado em `RUSTRDM_GOOGLE_OAUTH_JSON`, arquivo local ignorado `client_secret_*.json` ou `.env.oauth`.
  - Builds públicos sem variáveis de OAuth compilam normalmente e permitem informar o Client ID/Secret próprio nas Configurações ou Tela de Bloqueio.
- **Documentação de Releases para GitHub**:
  - Adicionado este arquivo `RELEASES.md` com o histórico completo das versões.

### Como compilar com credenciais Google OAuth embutidas no Build
```bash
export RUSTRDM_GOOGLE_CLIENT_ID="seu-client-id.apps.googleusercontent.com"
export RUSTRDM_GOOGLE_CLIENT_SECRET="seu-client-secret"
cargo build --release
```
No GitHub Actions (`.github/workflows/release.yml`), cadastre os Secrets `RUSTRDM_GOOGLE_CLIENT_ID` e `RUSTRDM_GOOGLE_CLIENT_SECRET` nas configurações do repositório.

### Instalação
- **Fedora / RHEL (`.rpm`)**:
  ```bash
  sudo dnf install ./dist/remote-access-manager-0.2.5-1.*.rpm
  ```
- **Debian / Ubuntu (`.deb`)**:
  ```bash
  sudo apt install ./dist/remote-access-manager_0.2.5_amd64.deb
  ```
- **Windows**: Execute `RemoteAccessManager-0.2.5-Setup.exe` (instalador) ou `remote-access-manager.exe` (portátil).

---

## v0.2.4 — Sistema de Temas, Paleta de Cores & Plano de Fundo Customizado

### Novidades
- **10 Temas Base (Escuros e Claros)**:
  - **Escuros**: `Midnight (Escuro)`, `Nord`, `Dracula`, `Catppuccin Mocha`, `Tokyo Night`, `Emerald Forest`, `Sunset Amber`.
  - **Claros**: `Clean Light (Claro)`, `Ocean Breeze (Claro)`, `Warm Sand (Claro)`.
- **Paleta de Cores de Destaque**:
  - Seletor visual com 9 opções (`Padrão do Tema`, `Azul`, `Esmeralda`, `Violeta`, `Rosa`, `Âmbar`, `Ciano`, `Vermelho`, `Turquesa`) aplicadas em botões, bordas ativas, badges e destaques.
- **Imagem de Plano de Fundo Customizável (por dispositivo)**:
  - Escolha uma imagem local (`PNG`, `JPG`, `JPEG`, `WEBP`, `BMP`) em **Configurações → Temas, Paleta de Cores & Plano de Fundo**.
  - Barra deslizante de **Escurecimento / Contraste (20%–95%)** com cartões e barra lateral translúcidos, mantendo máxima legibilidade dos textos e sessões.
- **Sincronização na Nuvem**:
  - O tema base, a paleta de destaque e a opacidade são salvos nas preferências criptografadas do cofre e sincronizados automaticamente com o Google Drive (enquanto o caminho local da imagem permanece por computador).

---

## v0.2.2 — Abas Destacáveis em Janelas Independentes (Multi-Monitor)

### Novidades
- Possibilidade de destacar qualquer aba aberta (**RDP**, **SSH** ou **SFTP**) para uma janela independente do sistema operacional (`↗`), permitindo distribuir sessões em múltiplos monitores.
- Botão rápido para reacoplar (`↙ Voltar p/ Aba`) à janela principal sem derrubar a conexão.
- Renderização RDP em faixas horizontais síncronas (`RdpFrameStrip`) com foco de teclado roteado corretamente por janela.

---

## v0.2.1 — Importação `.rdg` do Microsoft RDCMan

### Novidades
- Importador nativo de arquivos `.rdg` do **Microsoft Remote Desktop Connection Manager (RDCMan)**, preservando grupos/pastas, servidores RDP, perfis e herança de credenciais, portas, resolução e área de transferência bidirecional.
- Detecção e contabilização segura de senhas protegidas por DPAPI do Windows.

---

## v0.2.0 — Systray Sincronizado, Ícone Oficial e Instalador Windows

### Novidades
- Ícone oficial aplicado em janelas, Systray, atalhos Linux (`.desktop` / `hicolor`), recursos Win32 (`.ico`) e instalador NSIS.
- Minimização real para a bandeja do sistema (**Systray**) compatível com Linux (Wayland/X11 via D-Bus `StatusNotifierItem`) e Windows.
- Diálogo de confirmação ao fechar a janela com opção *"Não perguntar novamente"*, sincronizado no cofre do Google Drive.
- Tela de bloqueio centralizada e pipeline completo de cross-compilação e instalador Windows (`RemoteAccessManager-Setup.exe`).

---

## v0.1.0 — Lançamento Inicial

### Novidades
- Gerenciador nativo de conexões **RDP**, **SSH**, **SFTP** e **VNC** em Rust (`iced 0.14`).
- Cofre **Local** separado do cofre **Google Drive** com criptografia ponta a ponta (**Argon2id + AES-256-GCM**) e login OAuth 2.0 + PKCE via Gmail.
- Importação do **Devolutions RDM** (`.rdm` / `.xml` / `.csv` / `.json`), busca/filtros, árvore de pastas, edição/movimentação de hosts e transferência bidirecional de área de transferência.
