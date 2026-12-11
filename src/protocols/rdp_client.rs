use crate::model::ConnectionEntry;
use crate::protocols::rdp::normalize_rdp_credentials;
use anyhow::{anyhow, Context, Result};
use futures::SinkExt;
use ironrdp_cliprdr::backend::CliprdrBackend;
use ironrdp_cliprdr::pdu::{
    ClipboardFormat, ClipboardFormatId, ClipboardGeneralCapabilityFlags, FileContentsRequest,
    FileContentsResponse, FormatDataRequest, FormatDataResponse, LockDataId,
};
use ironrdp_cliprdr::CliprdrClient;
use ironrdp_connector::connection_activation::ConnectionActivationState;
use ironrdp_connector::{
    ClientConnector, Config as ConnectorConfig, Credentials, DesktopSize, ServerName, State as _,
};
use ironrdp_core::{AsAny, IntoOwned as _, WriteBuf};
use ironrdp_displaycontrol::client::DisplayControlClient;
use ironrdp_displaycontrol::pdu::MonitorLayoutEntry;
use ironrdp_dvc::DrdynvcClient;
use ironrdp_graphics::image_processing::PixelFormat;
use ironrdp_input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations};
use ironrdp_pdu::gcc::{ConnectionType, KeyboardType};
use ironrdp_pdu::rdp::capability_sets::{MajorPlatformType, RailSupportLevel};
use ironrdp_pdu::rdp::client_info::{CompressionType, PerformanceFlags, TimezoneInfo};
use ironrdp_session::image::DecodedImage;
use ironrdp_session::{ActiveStage, ActiveStageBuilder, ActiveStageOutput};
use ironrdp_tls::CertificateValidation;
use ironrdp_tokio::reqwest::ReqwestNetworkClient;
use ironrdp_tokio::{FramedWrite as _, TokioFramed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RdpMouseButton {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

impl From<RdpMouseButton> for MouseButton {
    fn from(value: RdpMouseButton) -> Self {
        match value {
            RdpMouseButton::Left => MouseButton::Left,
            RdpMouseButton::Right => MouseButton::Right,
            RdpMouseButton::Middle => MouseButton::Middle,
            RdpMouseButton::X1 => MouseButton::X1,
            RdpMouseButton::X2 => MouseButton::X2,
        }
    }
}

#[derive(Debug, Clone)]
pub enum RdpCommand {
    MouseMove { x: u16, y: u16 },
    MouseButton { button: RdpMouseButton, pressed: bool },
    MouseWheel { vertical: bool, steps: i16 },
    Key { scancode: u8, extended: bool, pressed: bool },
    UnicodeKey { ch: char, pressed: bool },
    SendCtrlAltDel,
    ClipboardTextFromLocal(String),
    Resize { width: u16, height: u16 },
    Disconnect,
}

#[derive(Debug, Clone)]
pub enum RdpEvent {
    Status(String),
    Connected {
        width: u16,
        height: u16,
        cmd_tx: mpsc::UnboundedSender<RdpCommand>,
    },
    Frame {
        width: u16,
        height: u16,
        rgba: Vec<u8>,
    },
    DesktopResized {
        width: u16,
        height: u16,
    },
    RemoteClipboardText(String),
    Disconnected(String),
    Error(String),
}

#[derive(Debug)]
enum ClipInternalEvent {
    SendInitialFormatList,
    RequestRemoteText(ClipboardFormatId),
    FulfillFormatDataRequest(FormatDataRequest),
    RemoteTextReceived(String),
}

#[derive(Debug)]
struct TextCliprdrBackend {
    tx: mpsc::UnboundedSender<ClipInternalEvent>,
}

impl TextCliprdrBackend {
    fn new(tx: mpsc::UnboundedSender<ClipInternalEvent>) -> Self {
        Self { tx }
    }
}

impl AsAny for TextCliprdrBackend {
    fn as_any(&self) -> &dyn core::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
        self
    }
}

impl CliprdrBackend for TextCliprdrBackend {
    fn temporary_directory(&self) -> &str {
        ""
    }

    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        ClipboardGeneralCapabilityFlags::USE_LONG_FORMAT_NAMES
    }

    fn on_ready(&mut self) {}

    fn on_request_format_list(&mut self) {
        let _ = self.tx.send(ClipInternalEvent::SendInitialFormatList);
    }

    fn on_process_negotiated_capabilities(&mut self, _capabilities: ClipboardGeneralCapabilityFlags) {}

    fn on_remote_copy(&mut self, available_formats: &[ClipboardFormat]) {
        let chosen = available_formats
            .iter()
            .find(|f| f.id == ClipboardFormatId::CF_UNICODETEXT)
            .or_else(|| {
                available_formats
                    .iter()
                    .find(|f| f.id == ClipboardFormatId::CF_TEXT)
            });
        if let Some(fmt) = chosen {
            let _ = self.tx.send(ClipInternalEvent::RequestRemoteText(fmt.id));
        }
    }

    fn on_format_data_request(&mut self, request: FormatDataRequest) {
        let _ = self
            .tx
            .send(ClipInternalEvent::FulfillFormatDataRequest(request));
    }

    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        if response.is_error() {
            return;
        }
        let decoded = response
            .to_unicode_string()
            .or_else(|_| response.to_string())
            .ok()
            .or_else(|| decode_clipboard_utf16le(response.data()));
        if let Some(text) = decoded {
            let normalized = text.replace("\r\n", "\n");
            if !normalized.is_empty() {
                let _ = self
                    .tx
                    .send(ClipInternalEvent::RemoteTextReceived(normalized));
            }
        }
    }

    fn on_file_contents_request(&mut self, _request: FileContentsRequest) {}

    fn on_file_contents_response(&mut self, _response: FileContentsResponse<'_>) {}

    fn on_lock(&mut self, _data_id: LockDataId) {}

    fn on_unlock(&mut self, _data_id: LockDataId) {}
}

pub fn parse_host_and_port(host: &str, port: u16) -> (String, u16) {
    let trimmed = host.trim();
    let default_port = if port == 0 { 3389 } else { port };

    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some((addr, after)) = rest.split_once(']') {
            if let Some(port_str) = after.strip_prefix(':') {
                if let Ok(parsed) = port_str.parse::<u16>() {
                    return (addr.to_string(), if parsed == 0 { default_port } else { parsed });
                }
            }
            return (addr.to_string(), default_port);
        }
    }

    if trimmed.matches(':').count() == 1 {
        if let Some((addr, suffix)) = trimmed.split_once(':') {
            if let Ok(parsed) = suffix.parse::<u16>() {
                return (
                    addr.trim().to_string(),
                    if parsed == 0 { default_port } else { parsed },
                );
            }
        }
    }

    (trimmed.to_string(), default_port)
}

pub fn clamp_even_resolution(width: u16, height: u16) -> (u16, u16) {
    let w = (width.clamp(640, 3840)) & !1;
    let h = (height.clamp(480, 2160)) & !1;
    (w.max(640), h.max(480))
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn encode_clipboard_utf16le(text: &str) -> Vec<u8> {
    let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
    let mut out = Vec::with_capacity((crlf.len() + 1) * 2);
    for unit in crlf.encode_utf16() {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out.extend_from_slice(&[0, 0]);
    out
}

pub fn decode_clipboard_utf16le(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for chunk in bytes.as_chunks::<2>().0 {
        let u = u16::from_le_bytes(*chunk);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    let decoded = String::from_utf16_lossy(&units).replace("\r\n", "\n");
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

pub fn format_rdp_error(context: &str, detail: &str) -> String {
    let lower = detail.to_ascii_lowercase();
    if lower.contains("connection refused") || lower.contains("conexão recusada") {
        return format!(
            "Falha RDP ({context}): conexão recusada ou porta fechada/firewall no host."
        );
    }
    if lower.contains("timed out") || lower.contains("timeout") {
        return format!("Falha RDP ({context}): tempo esgotado ao conectar ao servidor.");
    }
    if lower.contains("dns")
        || lower.contains("failed to lookup address")
        || lower.contains("name or service not known")
    {
        return format!("Falha RDP ({context}): não foi possível resolver o endereço do host.");
    }
    if lower.contains("hybrid_required_by_server") {
        return format!(
            "Falha RDP ({context}): o servidor exige NLA (CredSSP). Informe usuário e senha para conectar."
        );
    }
    if lower.contains("logon_failure")
        || lower.contains("wrong_password")
        || lower.contains("status_logon_failure")
        || lower.contains("authentication")
        || lower.contains("credssp")
            && (lower.contains("denied") || lower.contains("invalid") || lower.contains("fail"))
    {
        return format!("Falha RDP ({context}): usuário, domínio ou senha inválidos.");
    }
    if lower.contains("certificate") || lower.contains("tls") && lower.contains("verify") {
        return format!(
            "Falha RDP ({context}): erro de certificado TLS. Marque 'Ignorar certificado' nas opções do host."
        );
    }
    format!("Falha RDP ({context}): {detail}")
}

pub fn spawn_rdp_stream(
    conn: ConnectionEntry,
    initial_width: u16,
    initial_height: u16,
) -> impl futures::Stream<Item = RdpEvent> + Send + 'static {
    iced::stream::channel(128, move |mut output: futures::channel::mpsc::Sender<RdpEvent>| async move {
        if let Err(err) = run_rdp_session(conn, initial_width, initial_height, &mut output).await {
            let _ = output.send(RdpEvent::Error(err.to_string())).await;
        }
    })
}

async fn run_rdp_session(
    conn: ConnectionEntry,
    initial_width: u16,
    initial_height: u16,
    output: &mut futures::channel::mpsc::Sender<RdpEvent>,
) -> Result<()> {
    let (host, port) = parse_host_and_port(&conn.host, conn.port);
    if host.is_empty() {
        return Err(anyhow!("Informe o host/IP para conectar via RDP."));
    }
    let addr_label = format!("{host}:{port}");
    let (req_w, req_h) = clamp_even_resolution(initial_width, initial_height);
    let (user, dom) = normalize_rdp_credentials(&conn.username, &conn.rdp.domain);
    let has_password = !conn.password.is_empty();

    let _ = output
        .send(RdpEvent::Status(format!("Conectando TCP em {addr_label}...")))
        .await;

    let tcp_stream = tokio::time::timeout(
        Duration::from_secs(15),
        TcpStream::connect((host.as_str(), port)),
    )
    .await
    .map_err(|_| anyhow!("{}", format_rdp_error(&addr_label, "timed out")))?
    .map_err(|e| anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())))?;

    let _ = tcp_stream.set_nodelay(true);
    let client_addr = tcp_stream
        .local_addr()
        .context("Falha ao obter endereço local do socket")?;

    let connector_config = ConnectorConfig {
        desktop_size: DesktopSize {
            width: req_w,
            height: req_h,
        },
        monitor_layout: None,
        desktop_scale_factor: 0,
        desktop_physical_size: None,
        desktop_orientation: None,
        device_scale_factor: None,
        monitor_extended_layout: None,
        relative_mouse_input: false,
        enable_tls: true,
        enable_credssp: has_password,
        enable_standard_rdp_security: false,
        credentials: Credentials::UsernamePassword {
            username: user,
            password: conn.password.clone(),
        },
        domain: if dom.is_empty() { None } else { Some(dom) },
        client_build: 0,
        client_name: "RemoteAccessMgr".to_string(),
        keyboard_type: KeyboardType::IBM_ENHANCED,
        keyboard_subtype: 0,
        keyboard_functional_keys_count: 12,
        keyboard_layout: 0,
        connection_type: ConnectionType::Lan,
        ime_file_name: String::new(),
        bitmap: None,
        dig_product_id: String::new(),
        client_dir: "C:\\Windows\\System32\\mstscax.dll".to_string(),
        alternate_shell: String::new(),
        work_dir: String::new(),
        remote_application_mode: false,
        rail_support_level: RailSupportLevel::empty(),
        platform: current_platform(),
        hardware_id: None,
        request_data: None,
        autologon: has_password,
        enable_audio_playback: false,
        enable_audio_capture: false,
        performance_flags: PerformanceFlags::default(),
        license_cache: None,
        timezone_info: TimezoneInfo::default(),
        compression_type: Some(CompressionType::Rdp61),
        enable_server_pointer: false,
        pointer_software_rendering: true,
        multitransport_flags: None,
        support_dyn_vc_gfx_protocol: false,
    };

    let (clip_tx, mut clip_rx) = mpsc::unbounded_channel::<ClipInternalEvent>();
    let shared_local_clip = Arc::new(Mutex::new(String::new()));

    let mut connector = ClientConnector::new(connector_config, client_addr);
    if conn.rdp.clipboard {
        let backend = Box::new(TextCliprdrBackend::new(clip_tx));
        connector.attach_static_channel(CliprdrClient::new(backend));
    }
    if conn.rdp.dynamic_resolution {
        let drdynvc = DrdynvcClient::new()
            .with_dynamic_channel(DisplayControlClient::new(|_| Ok(Vec::new())));
        connector.attach_static_channel(drdynvc);
    }

    let mut framed = TokioFramed::new(tcp_stream);
    let _ = output
        .send(RdpEvent::Status(format!(
            "Negociando protocolo RDP com {addr_label}..."
        )))
        .await;

    let should_upgrade = ironrdp_tokio::connect_begin(&mut framed, &mut connector)
        .await
        .map_err(|e| anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())))?;

    let initial_stream = framed.into_inner_no_leftover();
    let cert_policy = if conn.rdp.ignore_cert {
        CertificateValidation::DangerouslyAcceptInvalidCertificate
    } else {
        CertificateValidation::Strict
    };

    let _ = output
        .send(RdpEvent::Status("Iniciando handshake TLS...".to_string()))
        .await;

    let (tls_stream, server_cert) =
        ironrdp_tls::upgrade_with_certificate_validation(initial_stream, &host, cert_policy)
            .await
            .map_err(|e| anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())))?;

    let server_public_key = ironrdp_tls::extract_tls_server_public_key(&server_cert)
        .ok_or_else(|| anyhow!("Falha ao extrair chave pública do certificado TLS do servidor."))?
        .to_vec();

    let upgraded = ironrdp_tokio::mark_as_upgraded(should_upgrade, &mut connector);
    let mut upgraded_framed = TokioFramed::new(tls_stream);

    if has_password {
        let _ = output
            .send(RdpEvent::Status("Autenticando (CredSSP / NLA)...".to_string()))
            .await;
    }

    let mut network_client = ReqwestNetworkClient::new();
    let outcome = ironrdp_tokio::connect_finalize(
        upgraded,
        connector,
        &mut upgraded_framed,
        &mut network_client,
        ServerName::new(host),
        server_public_key,
        None,
    )
    .await
    .map_err(|e| anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())))?;

    let connection_result = outcome
        .into_connected()
        .map_err(|e| anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())))?;

    let activation_factory = connection_result.activation_factory;
    let desktop_w = connection_result.desktop_size.width;
    let desktop_h = connection_result.desktop_size.height;

    let mut image = DecodedImage::new(PixelFormat::RgbA32, desktop_w, desktop_h);
    let mut active_stage = ActiveStageBuilder {
        static_channels: connection_result.static_channels,
        user_channel_id: connection_result.user_channel_id,
        io_channel_id: connection_result.io_channel_id,
        message_channel_id: connection_result.message_channel_id,
        share_id: connection_result.share_id,
        compression_type: connection_result.compression_type,
        enable_server_pointer: connection_result.enable_server_pointer,
        pointer_software_rendering: connection_result.pointer_software_rendering,
    }
    .build();

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<RdpCommand>();
    let _ = output
        .send(RdpEvent::Connected {
            width: desktop_w,
            height: desktop_h,
            cmd_tx,
        })
        .await;

    let mut input_db = Database::new();
    let mut frame_tick = tokio::time::interval(Duration::from_millis(33));
    frame_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut dirty = true;
    let mut disconnect_reason: Option<String> = None;
    let mut queued_cmd: Option<RdpCommand> = None;

    loop {
        if let Some(mut cmd) = queued_cmd.take() {
            if let RdpCommand::MouseMove { mut x, mut y } = cmd {
                while let Ok(next) = cmd_rx.try_recv() {
                    if let RdpCommand::MouseMove { x: nx, y: ny } = next {
                        x = nx;
                        y = ny;
                    } else {
                        queued_cmd = Some(next);
                        break;
                    }
                }
                cmd = RdpCommand::MouseMove { x, y };
            }
            if let Some(reason) = handle_rdp_command(
                cmd,
                &mut active_stage,
                &mut image,
                &mut upgraded_framed,
                &mut input_db,
                &shared_local_clip,
                &mut dirty,
            )
            .await?
            {
                disconnect_reason = Some(reason);
                break;
            }
            continue;
        }

        tokio::select! {
            Some(cmd) = cmd_rx.recv() => {
                queued_cmd = Some(cmd);
            }

            Some(clip_evt) = clip_rx.recv() => {
                match clip_evt {
                    ClipInternalEvent::SendInitialFormatList => {
                        let has_text = shared_local_clip
                            .lock()
                            .map(|g| !g.is_empty())
                            .unwrap_or(false);
                        let formats = if has_text {
                            vec![ClipboardFormat::new(ClipboardFormatId::CF_UNICODETEXT)]
                        } else {
                            Vec::new()
                        };
                        if let Some(cliprdr) = active_stage.get_svc_processor_mut::<CliprdrClient>() {
                            if let Ok(msgs) = cliprdr.initiate_copy(&formats) {
                                if let Ok(frame) = active_stage.process_svc_processor_messages(msgs) {
                                    let _ = upgraded_framed.write_all(&frame).await;
                                }
                            }
                        }
                    }
                    ClipInternalEvent::RequestRemoteText(fmt_id) => {
                        if let Some(cliprdr) = active_stage.get_svc_processor_mut::<CliprdrClient>() {
                            if let Ok(msgs) = cliprdr.initiate_paste(fmt_id) {
                                if let Ok(frame) = active_stage.process_svc_processor_messages(msgs) {
                                    let _ = upgraded_framed.write_all(&frame).await;
                                }
                            }
                        }
                    }
                    ClipInternalEvent::FulfillFormatDataRequest(req) => {
                        let text = shared_local_clip
                            .lock()
                            .map(|g| g.clone())
                            .unwrap_or_default();
                        let crlf = text.replace("\r\n", "\n").replace('\n', "\r\n");
                        let resp = if req.format == ClipboardFormatId::CF_UNICODETEXT {
                            FormatDataResponse::new_unicode_string(&crlf).into_owned()
                        } else if req.format == ClipboardFormatId::CF_TEXT {
                            FormatDataResponse::new_string(&crlf).into_owned()
                        } else {
                            FormatDataResponse::new_error().into_owned()
                        };
                        if let Some(cliprdr) = active_stage.get_svc_processor_mut::<CliprdrClient>() {
                            if let Ok(msgs) = cliprdr.submit_format_data(resp) {
                                if let Ok(frame) = active_stage.process_svc_processor_messages(msgs) {
                                    let _ = upgraded_framed.write_all(&frame).await;
                                }
                            }
                        }
                    }
                    ClipInternalEvent::RemoteTextReceived(text) => {
                        let _ = output.send(RdpEvent::RemoteClipboardText(text)).await;
                    }
                }
            }

            pdu_res = upgraded_framed.read_pdu() => {
                let (action, payload) = match pdu_res {
                    Ok(pair) => pair,
                    Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                        disconnect_reason = Some("Conexão encerrada pelo servidor RDP.".to_string());
                        break;
                    }
                    Err(e) => {
                        return Err(anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())));
                    }
                };

                let outputs = active_stage
                    .process(&mut image, action, &payload, upgraded_framed.last_read_at())
                    .map_err(|e| anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())))?;

                let mut need_reactivate = false;
                for out in outputs {
                    match out {
                        ActiveStageOutput::ResponseFrame(frame) => {
                            if !frame.is_empty() {
                                upgraded_framed.write_all(&frame).await?;
                            }
                        }
                        ActiveStageOutput::GraphicsUpdate(_) => {
                            dirty = true;
                        }
                        ActiveStageOutput::DeactivateAll => {
                            need_reactivate = true;
                        }
                        ActiveStageOutput::Terminate(reason) => {
                            disconnect_reason = Some(format!("Sessão RDP finalizada: {reason:?}"));
                            break;
                        }
                        _ => {}
                    }
                }

                if disconnect_reason.is_some() {
                    break;
                }

                if need_reactivate {
                    let mut activation = activation_factory.create();
                    let mut buf = WriteBuf::new();
                    while !activation.connection_activation_state().is_terminal() {
                        ironrdp_tokio::single_sequence_step(&mut upgraded_framed, &mut activation, &mut buf)
                            .await
                            .map_err(|e| anyhow!("{}", format_rdp_error(&addr_label, &e.to_string())))?;
                    }
                    if let ConnectionActivationState::Finalized {
                        desktop_size,
                        share_id,
                        enable_server_pointer,
                        pointer_software_rendering,
                        static_channel_chunk_size,
                        ..
                    } = activation.connection_activation_state()
                    {
                        let io_id = activation.io_channel_id();
                        let user_id = activation.user_channel_id();
                        image = DecodedImage::new(
                            PixelFormat::RgbA32,
                            desktop_size.width,
                            desktop_size.height,
                        );
                        active_stage.reactivate(
                            io_id,
                            user_id,
                            share_id,
                            enable_server_pointer,
                            pointer_software_rendering,
                            static_channel_chunk_size,
                        );
                        dirty = true;
                        let _ = output
                            .send(RdpEvent::DesktopResized {
                                width: desktop_size.width,
                                height: desktop_size.height,
                            })
                            .await;
                    }
                }
            }

            _ = frame_tick.tick(), if dirty => {
                dirty = false;
                let w = image.width();
                let h = image.height();
                let rgba = image.data().to_vec();
                if rgba.len() == usize::from(w) * usize::from(h) * 4 {
                    let _ = output
                        .send(RdpEvent::Frame {
                            width: w,
                            height: h,
                            rgba,
                        })
                        .await;
                }
            }
        }
    }

    let _ = output
        .send(RdpEvent::Disconnected(
            disconnect_reason.unwrap_or_else(|| "Sessão RDP encerrada.".to_string()),
        ))
        .await;
    Ok(())
}

async fn handle_rdp_command<S>(
    cmd: RdpCommand,
    active_stage: &mut ActiveStage,
    image: &mut DecodedImage,
    framed: &mut TokioFramed<S>,
    input_db: &mut Database,
    shared_local_clip: &Arc<Mutex<String>>,
    dirty: &mut bool,
) -> Result<Option<String>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Sync + Unpin,
{
    match cmd {
        RdpCommand::Disconnect => {
            if let Ok(frames) = active_stage.graceful_shutdown() {
                for out in frames {
                    if let ActiveStageOutput::ResponseFrame(frame) = out {
                        let _ = framed.write_all(&frame).await;
                    }
                }
            }
            return Ok(Some("Sessão RDP encerrada pelo usuário.".to_string()));
        }
        RdpCommand::MouseMove { x, y } => {
            let events = input_db.apply([Operation::MouseMove(MousePosition { x, y })]);
            send_input_events(active_stage, image, framed, &events, dirty).await?;
        }
        RdpCommand::MouseButton { button, pressed } => {
            let op = if pressed {
                Operation::MouseButtonPressed(button.into())
            } else {
                Operation::MouseButtonReleased(button.into())
            };
            let events = input_db.apply([op]);
            send_input_events(active_stage, image, framed, &events, dirty).await?;
        }
        RdpCommand::MouseWheel { vertical, steps } => {
            let events = input_db.apply([Operation::WheelRotations(WheelRotations {
                is_vertical: vertical,
                rotation_units: steps,
            })]);
            send_input_events(active_stage, image, framed, &events, dirty).await?;
        }
        RdpCommand::Key {
            scancode,
            extended,
            pressed,
        } => {
            let sc = Scancode::from_u8(extended, scancode);
            let op = if pressed {
                Operation::KeyPressed(sc)
            } else {
                Operation::KeyReleased(sc)
            };
            let events = input_db.apply([op]);
            send_input_events(active_stage, image, framed, &events, dirty).await?;
        }
        RdpCommand::UnicodeKey { ch, pressed } => {
            let op = if pressed {
                Operation::UnicodeKeyPressed(ch)
            } else {
                Operation::UnicodeKeyReleased(ch)
            };
            let events = input_db.apply([op]);
            send_input_events(active_stage, image, framed, &events, dirty).await?;
        }
        RdpCommand::SendCtrlAltDel => {
            let ctrl = Scancode::from_u8(false, 0x1D);
            let alt = Scancode::from_u8(false, 0x38);
            let del = Scancode::from_u8(true, 0x53);
            let events = input_db.apply([
                Operation::KeyPressed(ctrl),
                Operation::KeyPressed(alt),
                Operation::KeyPressed(del),
                Operation::KeyReleased(del),
                Operation::KeyReleased(alt),
                Operation::KeyReleased(ctrl),
            ]);
            send_input_events(active_stage, image, framed, &events, dirty).await?;
        }
        RdpCommand::ClipboardTextFromLocal(text) => {
            if let Ok(mut guard) = shared_local_clip.lock() {
                *guard = text.clone();
            }
            let formats = if text.is_empty() {
                Vec::new()
            } else {
                vec![
                    ClipboardFormat::new(ClipboardFormatId::CF_UNICODETEXT),
                    ClipboardFormat::new(ClipboardFormatId::CF_TEXT),
                ]
            };
            if let Some(cliprdr) = active_stage.get_svc_processor_mut::<CliprdrClient>() {
                if let Ok(msgs) = cliprdr.initiate_copy(&formats) {
                    if let Ok(frame) = active_stage.process_svc_processor_messages(msgs) {
                        let _ = framed.write_all(&frame).await;
                    }
                }
            }
        }
        RdpCommand::Resize { width, height } => {
            let (w, h) = clamp_even_resolution(width, height);
            let (adj_w, adj_h) = MonitorLayoutEntry::adjust_display_size(u32::from(w), u32::from(h));
            if let Some(Ok(frame)) = active_stage.encode_resize(adj_w, adj_h, None, None) {
                let _ = framed.write_all(&frame).await;
            }
        }
    }
    Ok(None)
}

async fn send_input_events<S>(
    active_stage: &mut ActiveStage,
    image: &mut DecodedImage,
    framed: &mut TokioFramed<S>,
    events: &[ironrdp_pdu::input::fast_path::FastPathInputEvent],
    dirty: &mut bool,
) -> Result<()>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + Sync + Unpin,
{
    if events.is_empty() {
        return Ok(());
    }
    let outputs = active_stage.process_fastpath_input(image, events)?;
    for out in outputs {
        match out {
            ActiveStageOutput::ResponseFrame(frame) => {
                if !frame.is_empty() {
                    framed.write_all(&frame).await?;
                }
            }
            ActiveStageOutput::GraphicsUpdate(_) => {
                *dirty = true;
            }
            _ => {}
        }
    }
    Ok(())
}

const fn current_platform() -> MajorPlatformType {
    #[cfg(target_os = "windows")]
    {
        MajorPlatformType::WINDOWS
    }
    #[cfg(target_os = "macos")]
    {
        MajorPlatformType::MACINTOSH
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        MajorPlatformType::UNIX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_host_and_port_handles_variants() {
        assert_eq!(parse_host_and_port("10.21.246.3", 3389), ("10.21.246.3".into(), 3389));
        assert_eq!(parse_host_and_port("10.21.246.3:3390", 3389), ("10.21.246.3".into(), 3390));
        assert_eq!(parse_host_and_port("10.21.246.3", 0), ("10.21.246.3".into(), 3389));
        assert_eq!(parse_host_and_port("[fe80::1]:3391", 3389), ("fe80::1".into(), 3391));
        assert_eq!(parse_host_and_port("fe80::1", 3389), ("fe80::1".into(), 3389));
    }

    #[test]
    fn clamp_even_resolution_bounds_and_parity() {
        assert_eq!(clamp_even_resolution(320, 200), (640, 480));
        assert_eq!(clamp_even_resolution(1365, 767), (1364, 766));
        assert_eq!(clamp_even_resolution(5000, 3000), (3840, 2160));
    }

    #[test]
    fn clipboard_utf16le_roundtrip() {
        let original = "Olá Windows!\nLinha 2";
        let bytes = encode_clipboard_utf16le(original);
        assert_eq!(decode_clipboard_utf16le(&bytes).as_deref(), Some(original));
        assert_eq!(decode_clipboard_utf16le(&[]), None);
    }

    #[test]
    fn friendly_rdp_errors_in_portuguese() {
        assert!(format_rdp_error("10.0.0.1:3389", "Connection refused").contains("recusada"));
        assert!(format_rdp_error("10.0.0.1:3389", "timed out").contains("esgotado"));
        assert!(
            format_rdp_error("10.0.0.1:3389", "HYBRID_REQUIRED_BY_SERVER")
                .contains("CredSSP")
        );
        assert!(
            format_rdp_error("10.0.0.1:3389", "STATUS_LOGON_FAILURE")
                .contains("inválidos")
        );
    }
}
