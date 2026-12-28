# Remote Access Manager

Gerenciador de conexões remotas 100% nativo em **Rust** com interface gráfica **iced 0.14**, desenvolvido para **Linux** e **Windows**, com cofre **Local** separado do cofre sincronizado e criptografado na conta **Google (Gmail / Google Drive)**.

## Recursos

- **Protocolos suportados (modo híbrido)**:
  - **SSH (Embutido em abas)**: cliente nativo assíncrono (`russh` + `vt100` + canvas `iced`) com suporte a cores ANSI 16/256/RGB, redimensionamento automático de PTY, scrollback, colar/copiar, autenticação por senha ou chave privada (arquivo ou PEM inline).
  - **SFTP (Embutido em abas)**: navegador de arquivos remoto (`russh-sftp`) com navegação por diretórios, criação de pastas, exclusão, upload e download com seletor de arquivos nativo (`rfd`).
  - **RDP (Nativo do sistema)**:
    - **Windows**: gera arquivo `.rdp` temporário + credencial efêmera via `cmdkey` e abre `mstsc.exe` (com limpeza automática).
    - **Linux**: detecta automaticamente `xfreerdp3`, `xfreerdp`, `sdl-freerdp`, `wlfreerdp` ou `remmina`, enviando a senha via `/from-stdin`.
  - **VNC (Nativo do sistema)**: detecta `vncviewer`, `xtigervncviewer`, `gvncviewer`, `remmina` (Linux) ou `vncviewer.exe` / `tvnviewer.exe` (Windows).
- **Cofre Criptografado Ponta a Ponta (Zero-Knowledge)**:
  - Derivação de chave com **Argon2id** (`64 MiB`, `t=3`, `p=1`).
  - Criptografia autenticada **AES-256-GCM** com metadados vinculados via **AAD** (`vault_id`, `revision`, `updated_at`).
  - A senha mestra nunca é salva localmente nem enviada ao Google Drive.
- **Separação entre Cofre Local e Google Drive**:
  - Ao conectar seu Gmail, as conexões salvas na nuvem aparecem imediatamente na seção **☁ Google Drive**, enquanto as conexões salvas apenas neste computador permanecem separadas na seção **💻 Local** (com opção de mover hosts entre Local e Google Drive com 1 clique).
- **Sincronização via Gmail + Google Drive (`appDataFolder`)**:
  - Login OAuth 2.0 com **PKCE** e callback local (`127.0.0.1`).
  - Armazena `rust_rdm_vault.enc` na pasta privada da aplicação (`appDataFolder`) do Google Drive do usuário, permitindo acessar e sincronizar suas conexões em qualquer computador Linux ou Windows.

---

## Compilação e Execução

### Linux (Fedora / Ubuntu / Debian)

Dependências recomendadas para clientes nativos RDP/VNC em runtime:

```bash
# Fedora
sudo dnf install freerdp tigervnc

# Ubuntu / Debian
sudo apt install freerdp2-x11 tigervnc-viewer
```

Compilar e executar:

```bash
cargo run --release
```

### Windows

No Windows 10/11, o `mstsc.exe` já vem instalado nativamente para RDP. Para VNC, instale o **TigerVNC** (opcional).

```powershell
cargo build --release
.\target\release\remote-access-manager.exe
```

---

## Empacotamento e Instaladores

### 1. Pacote `.rpm` para Fedora (com dependências)

Para gerar o `.rpm` em `dist/`:

```bash
./packaging/linux/build-rpm.sh
```

Para instalar o `.rpm` gerado no Fedora (instalando automaticamente `freerdp`, `tigervnc` e bibliotecas gráficas necessárias):

```bash
sudo dnf install ./dist/remote-access-manager-0.2.10-1.*.rpm
```

### 2. Executável `.exe` e Instalador para Windows (`RemoteAccessManager-0.2.10-Setup.exe`)

**Opção A — Gerar direto pelo Fedora (cross-compile + NSIS):**

```bash
sudo dnf install -y mingw64-gcc mingw64-nsis
./packaging/windows/build-windows-from-linux.sh
```

**Opção B — Gerar nativamente no Windows (PowerShell + NSIS ou Inno Setup):**

```powershell
winget install NSIS.NSIS
.\packaging\windows\build-windows.ps1
```

Os arquivos finais serão gerados em `dist\remote-access-manager.exe` e `dist\RemoteAccessManager-0.2.10-Setup.exe`.

Consulte também o histórico de alterações completo em [RELEASES.md](RELEASES.md).

---

## Como Configurar o Login com Gmail (Google OAuth 2.0)

Para que o aplicativo conecte à sua conta Google e salve o cofre criptografado no Google Drive:

1. Acesse o [Google Cloud Console](https://console.cloud.google.com/).
2. Crie um novo projeto (ex: `Remote Access Manager`).
3. Vá em **APIs e serviços → Biblioteca**, pesquise **Google Drive API** e clique em **Ativar**.
4. Vá em **APIs e serviços → Tela de permissão OAuth**:
   - Escolha **Externo** (ou Interno se usar Google Workspace).
   - Em **Escopos**, adicione `https://www.googleapis.com/auth/drive.appdata`, `openid`, `email` e `profile`.
   - Se o app ficar em modo de teste, adicione o(s) seu(s) e-mail(s) `@gmail.com` em **Usuários de teste**.
5. Vá em **APIs e serviços → Credenciais → Criar credenciais → ID do cliente OAuth**:
   - Tipo de aplicativo: **App para computador (Desktop app)**.
   - Copie o **Client ID** (e o **Client Secret**, se exibido).
6. No **Remote Access Manager** (na tela inicial ou em **Configurações**), cole o **Client ID** (e o Client Secret, se houver) — ou injete no build/ambiente com `RUSTRDM_GOOGLE_CLIENT_ID` e `RUSTRDM_GOOGLE_CLIENT_SECRET` (ou `client_secret_*.json` local / `.env.oauth` fora do Git) — e clique em **Entrar com Google (Gmail)**.

> **Importante:** Sempre lembre da sua **Senha Mestra**. Como o cofre é criptografado localmente antes do upload para o Google Drive, não existe recuperação caso você perca a senha mestra.

---

## Importar do Devolutions RDM, Microsoft RDCMan ou Windows RDP (`.rdm` / `.rdg` / `.rdp` / `.csv` / `.json`)

Você pode migrar suas sessões pelo botão **Importar** na barra lateral ou em **Configurações → Importar arquivo(s) (.rdm / .rdg / .rdp)...**:

- **`.rdp` (Conexão de Área de Trabalho Remota do Windows)**: importa um ou vários arquivos `.rdp` (UTF-16LE/BE ou UTF-8), lendo `full address`, `server port` (decimal ou hexadecimal), `username`/`domain`, resolução (`desktopwidth`/`desktopheight`), tela cheia (`screen mode id`), área de transferência (`redirectclipboard`), resolução dinâmica e metadados (`gatewayhostname`, `alternate shell`, `drivestoredirect`). Senhas protegidas pelo DPAPI do Windows (`password 51:b:`) são contabilizadas no resumo e mantidas vazias por segurança.
- **`.rdm` / `.xml` (Devolutions RDM)**: importa a árvore completa de pastas (`Group`), subconexões e entradas **RDP**, **SSH**, **SFTP** e **VNC** (exporte sem criptografia Master Key). Como o Devolutions protege senhas dentro de `<SafePassword>`, essas entradas são importadas sem a senha.
- **`.rdg` (Microsoft Remote Desktop Connection Manager / RDCMan)**: importa grupos (`<file>` / `<group>`), servidores RDP (`<server>`), perfis e herança de credenciais (`<credentialsProfiles>` / `<logonCredentials>`), portas, resolução e redirecionamento de área de transferência. Senhas em texto claro (`storeAsClearText="True"`) são importadas; senhas criptografadas pelo DPAPI do Windows são contabilizadas no resumo e mantidas vazias por segurança.
- **`.csv` / `.json`**: para trazer **também as senhas**, no Devolutions RDM vá em **File → Export → Export All Entries (.csv ou .json)** marcando **Include credentials**, e importe o arquivo gerado no Remote Access Manager.

---

## Verificação e Testes

```bash
cargo test
cargo clippy --all-targets
cargo build --release
```
