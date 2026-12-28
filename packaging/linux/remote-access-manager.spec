%global debug_package %{nil}
%define _build_id_links none

Name:           remote-access-manager
Version:        0.2.10
Release:        1%{?dist}
Summary:        Gerenciador de conexões remotas (RDP, SSH, SFTP, VNC) em Rust com cofre criptografado e Google Drive
License:        MIT
URL:            https://github.com/cdcstelles/remote-access-manager

Source0:        remote-access-manager
Source1:        remote-access-manager.desktop
Source2:        remote-access-manager.svg
Source3:        README.md
Source4:        remote-access-manager-48.png
Source5:        remote-access-manager-128.png
Source6:        remote-access-manager-256.png

# Clientes remotos nativos (RDP/VNC) e bibliotecas gráficas/sistema
Requires:       freerdp
Requires:       tigervnc
Requires:       libxkbcommon
Requires:       fontconfig
Requires:       libwayland-client
Requires:       libX11
Requires:       mesa-libEGL
Requires:       vulkan-loader
Recommends:     xdg-desktop-portal

%description
Remote Access Manager é um gerenciador nativo de conexões remotas escrito em
Rust com interface gráfica iced. Suporta SSH (terminal embutido), SFTP
(navegador de arquivos embutido), RDP (via FreeRDP) e VNC (via TigerVNC),
além de importação do Devolutions RDM (.rdm/.csv/.json), cofre local separado
e sincronização criptografada ponta a ponta (Argon2id + AES-256-GCM) no
Google Drive via login Gmail.

%prep
# Binário e assets já compilados/preparados em SOURCES

%build
# Compilado previamente via Cargo --release

%install
install -Dm755 %{SOURCE0} %{buildroot}%{_bindir}/remote-access-manager
install -Dm644 %{SOURCE1} %{buildroot}%{_datadir}/applications/remote-access-manager.desktop
install -Dm644 %{SOURCE2} %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/remote-access-manager.svg
install -Dm644 %{SOURCE4} %{buildroot}%{_datadir}/icons/hicolor/48x48/apps/remote-access-manager.png
install -Dm644 %{SOURCE5} %{buildroot}%{_datadir}/icons/hicolor/128x128/apps/remote-access-manager.png
install -Dm644 %{SOURCE6} %{buildroot}%{_datadir}/icons/hicolor/256x256/apps/remote-access-manager.png
install -Dm644 %{SOURCE5} %{buildroot}%{_datadir}/pixmaps/remote-access-manager.png
install -Dm644 %{SOURCE3} %{buildroot}%{_docdir}/%{name}/README.md

%post
/usr/bin/update-desktop-database %{_datadir}/applications >/dev/null 2>&1 || :
/usr/bin/gtk-update-icon-cache -f -t %{_datadir}/icons/hicolor >/dev/null 2>&1 || :

%postun
/usr/bin/update-desktop-database %{_datadir}/applications >/dev/null 2>&1 || :
/usr/bin/gtk-update-icon-cache -f -t %{_datadir}/icons/hicolor >/dev/null 2>&1 || :

%files
%doc %{_docdir}/%{name}/README.md
%{_bindir}/remote-access-manager
%{_datadir}/applications/remote-access-manager.desktop
%{_datadir}/icons/hicolor/scalable/apps/remote-access-manager.svg
%{_datadir}/icons/hicolor/48x48/apps/remote-access-manager.png
%{_datadir}/icons/hicolor/128x128/apps/remote-access-manager.png
%{_datadir}/icons/hicolor/256x256/apps/remote-access-manager.png
%{_datadir}/pixmaps/remote-access-manager.png

%changelog
* Mon Dec 28 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.10-1
- Importação de arquivos .rdp do Windows (UTF-16LE/BE/UTF-8), seleção de múltiplos arquivos, detecção de senha DPAPI e metadados (gateway, shell alternativo, drives)

* Mon Dec 28 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.9-1
- Release de validação do fluxo completo de auto-update via GitHub Releases (v0.2.8 -> v0.2.9)

* Mon Dec 28 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.8-1
- Suporte aos certificados TLS nativos do sistema operacional (rustls-tls-native-roots) no auto-update e Google Drive para redes com proxy/firewall SSL (ex.: Fortinet)
- Mensagens de erro detalhadas (cadeia completa de causa) e correção de contraste na barra de status com imagem de fundo

* Mon Dec 28 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.7-1
- Auto-update via GitHub Releases (kassi0/RDM) com verificação SHA-256, banner na interface e suporte a Linux (.rpm/.deb via pkexec) e Windows (Setup.exe silencioso / portátil)
- Workflow GitHub Actions atualizado para gerar .rpm, .deb, .exe, Setup.exe e SHA256SUMS.txt automaticamente ao publicar tags

* Mon Dec 28 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.6-1
- Guia de ajuda passo a passo para criar Client ID e Client Secret do Google OAuth na Tela de Bloqueio e em Configurações
- Recompilação com credenciais Google OAuth rotacionadas injetadas no build

* Tue Dec 15 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.5-1
- Trava de instância única ciente do Systray com aviso ao tentar abrir duplicata e Google OAuth injetado no build (sem hardcode)
- Adicionado arquivo RELEASES.md com histórico completo para GitHub Releases

* Tue Dec 15 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.4-1
- Sistema de temas (10 paletas escuras e claras), paleta de cores de destaque e imagem de plano de fundo com controle de contraste

* Tue Dec 15 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.2-1
- Abas destacáveis (RDP, SSH e SFTP) em janelas independentes para múltiplas telas

* Tue Dec 15 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.1-1
- Suporte para importação de arquivos .rdg do Microsoft Remote Desktop Connection Manager (RDCMan)

* Mon Dec 14 2026 Remote Access Manager Maintainers <dev@localhost> - 0.2.0-1
- Credenciais Google OAuth embutidas por padrão e melhorias nos metadados/empacotamento Windows

* Fri Dec 11 2026 Remote Access Manager Maintainers <dev@localhost> - 0.1.0-1
- Pacote RPM inicial para Fedora com dependências nativas (RDP/VNC/Wayland/X11/Vulkan)
